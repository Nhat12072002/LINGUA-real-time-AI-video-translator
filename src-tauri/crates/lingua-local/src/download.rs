//! Downloads models and knows which ones are installed.
//!
//! A model is collected in `<root>/<id>.partial/` and renamed to `<root>/<id>/` when every file is complete
//! and verified. While a file is incomplete, a journal next to it lists the hash of every finished block, so
//! that a restarted program can check what it finds and ask only for the rest.

use crate::catalog::{CATALOG, CatalogEntry, ModelFile};
use lingua_providers::network::{system_proxy, tls_error};
use lingua_types::{AppError, AppResult, DownloadProgress, DownloadState, ErrorCode, LocalModel};
use reqwest::{Response, StatusCode, header};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::ops::Range;
use std::os::windows::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::task::JoinSet;
use tokio::time::MissedTickBehavior;
use tokio_util::sync::CancellationToken;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::core::HSTRING;

/// Space that stays free for Windows and other programs.
const DISK_RESERVE: u64 = 1_000_000_000;
/// Attempts in a row without any progress before a download fails.
const MAX_FAILURES: u32 = 6;
const MAX_PAUSE: Duration = Duration::from_secs(60);
const MANIFEST: &str = "model.json";
const JOURNAL_EXTENSION: &str = "blocks";

pub type ProgressFn = Arc<dyn Fn(DownloadProgress) + Send + Sync>;

/// A client for public files. It follows redirects, which the hosts of the models need, and must therefore
/// never be used with a key.
pub fn download_client() -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .proxy(system_proxy())
        .connect_timeout(Duration::from_secs(15))
        .user_agent(concat!("LINGUA/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::limited(5))
        // Parallel requests over one HTTP/2 connection would stall together.
        .http1_only()
        .build()
        .map_err(|e| AppError::internal(format!("The download client could not start: {e}")))
}

/// Numbers that tests make smaller.
struct Rules {
    connections: usize,
    /// Unit of the journal, and what an interrupted connection can lose at most.
    block: u64,
    /// Blocks in one request. Every request costs a redirect, so they should not be small.
    blocks_per_request: usize,
    /// A connection that delivers less than `stall_bytes` in this time is replaced.
    stall: Duration,
    stall_bytes: usize,
    first_pause: Duration,
    report_every: Duration,
    free_space: fn(&Path) -> io::Result<u64>,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            // One connection already filled a line of 15 MB/s. The second one helps when the first is slow, and
            // four were not faster in any repeatable way.
            connections: 2,
            block: 4 << 20,
            blocks_per_request: 8,
            stall: Duration::from_secs(10),
            stall_bytes: 32 << 10,
            first_pause: Duration::from_secs(1),
            report_every: Duration::from_millis(250),
            free_space,
        }
    }
}

/// The folder with the models.
pub struct ModelStore {
    root: PathBuf,
    client: reqwest::Client,
    catalog: &'static [CatalogEntry],
    rules: Rules,
    queue: Mutex<Queue>,
}

#[derive(Default)]
struct Queue {
    /// The first one may be running, the others wait.
    jobs: VecDeque<Job>,
    running: bool,
}

struct Job {
    entry: &'static CatalogEntry,
    progress: DownloadProgress,
    /// The caller knows that it is queued. Before that it must not start.
    announced: bool,
    started: bool,
    stop: CancellationToken,
    report: ProgressFn,
}

impl ModelStore {
    /// `client` comes from [`download_client`].
    pub fn new(root: PathBuf, client: reqwest::Client) -> Arc<Self> {
        Self::with_rules(root, client, &CATALOG, Rules::default())
    }

    fn with_rules(root: PathBuf, client: reqwest::Client, catalog: &'static [CatalogEntry], rules: Rules) -> Arc<Self> {
        Arc::new(Self { root, client, catalog, rules, queue: Mutex::default() })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn list(&self) -> Vec<LocalModel> {
        self.catalog.iter().map(|e| e.describe(self.is_complete(e))).collect()
    }

    /// Compares names, sizes and the manifest. The hashes were checked when the model was installed.
    pub fn is_installed(&self, id: &str) -> bool {
        self.entry(id).is_ok_and(|e| self.is_complete(e))
    }

    /// Folder of an installed model.
    pub fn folder(&self, id: &str) -> AppResult<PathBuf> {
        let entry = self.entry(id)?;
        if self.is_complete(entry) {
            return Ok(self.model_folder(entry));
        }
        Err(AppError::new(ErrorCode::ModelNotInstalled, format!("{} is not installed.", entry.name))
            .with_hint(format!("Download it first ({}).", size_text(entry.download_bytes()))))
    }

    /// Queues the models and returns at once. Progress goes to the callback, at most four times per second for
    /// each model, plus every change of state. Models that are already queued are skipped.
    /// Must be called inside a Tokio runtime. The callback must not block.
    pub fn download(self: &Arc<Self>, ids: &[String], progress: ProgressFn) -> AppResult<()> {
        let entries = ids.iter().map(|id| self.entry(id)).collect::<AppResult<Vec<_>>>()?;
        let runtime = tokio::runtime::Handle::try_current().map_err(|_| {
            AppError::internal("The download could not start.").with_hint("Restart LINGUA and try again.")
        })?;
        for entry in entries {
            let queued = DownloadProgress {
                model_id: entry.id.into(),
                state: DownloadState::Queued,
                downloaded_bytes: 0,
                total_bytes: entry.download_bytes(),
                bytes_per_second: 0,
                error: None,
            };
            {
                let mut queue = self.queue();
                if queue.jobs.iter().any(|j| j.entry.id == entry.id) {
                    continue;
                }
                queue.jobs.push_back(Job {
                    entry,
                    progress: queued.clone(),
                    announced: false,
                    started: false,
                    stop: CancellationToken::new(),
                    report: progress.clone(),
                });
            }
            progress(queued);
        }
        let mut queue = self.queue();
        queue.jobs.iter_mut().filter(|j| ids.contains(&j.progress.model_id)).for_each(|j| j.announced = true);
        if !queue.running && !queue.jobs.is_empty() {
            queue.running = true;
            runtime.spawn(self.clone().run_queue());
        }
        Ok(())
    }

    /// Stops a download and removes what it has loaded so far, also in an earlier attempt. Closing the program,
    /// on the other hand, keeps the loaded part for the next attempt. Must be called inside a Tokio runtime.
    pub fn cancel(&self, id: &str) {
        let waiting = {
            let mut queue = self.queue();
            match queue.jobs.iter().position(|j| j.entry.id == id) {
                Some(i) if queue.jobs[i].started => {
                    queue.jobs[i].stop.cancel();
                    None
                }
                Some(i) => {
                    // A part from an earlier attempt gets another name while the queue is locked, so that a new
                    // download of the model never finds half of it.
                    let entry = queue.jobs[i].entry;
                    let _ = fs::rename(self.partial_folder(entry), self.retired_folder(entry));
                    queue.jobs.remove(i)
                }
                None => None,
            }
        };
        if let Some(mut job) = waiting {
            let (model, retired) = (job.entry.id, self.retired_folder(job.entry));
            tokio::task::spawn_blocking(move || {
                if let Err(error) = remove_folder(&retired) {
                    tracing::warn!(model, %error, "a cancelled download could not be removed");
                }
            });
            job.progress.state = DownloadState::Cancelled;
            (job.report)(job.progress);
        }
    }

    /// Running and waiting downloads, in order.
    pub fn active(&self) -> Vec<DownloadProgress> {
        self.queue().jobs.iter().map(|j| j.progress.clone()).collect()
    }

    /// Downloads that ended before they were complete and that nobody has started again, also those of an earlier
    /// run. Their files keep the space of the whole model.
    pub fn interrupted(&self) -> Vec<DownloadProgress> {
        let waiting = self.active();
        let is_left = |entry: &&CatalogEntry| {
            self.partial_folder(entry).exists()
                && !self.is_complete(entry)
                && !waiting.iter().any(|download| download.model_id == entry.id)
        };
        let describe = |entry: &CatalogEntry| DownloadProgress {
            model_id: entry.id.into(),
            state: DownloadState::Failed,
            downloaded_bytes: 0,
            total_bytes: entry.download_bytes(),
            bytes_per_second: 0,
            error: Some(
                AppError::new(ErrorCode::DownloadFailed, "The download was interrupted.")
                    .with_hint("Try again, and it goes on where it has stopped."),
            ),
        };
        self.catalog.iter().filter(is_left).map(describe).collect()
    }

    /// Removes a model and the remains of an interrupted download. Works on the disk, so do not call it from
    /// an async task directly.
    pub fn delete(&self, id: &str) -> AppResult<()> {
        let entry = self.entry(id)?;
        if self.queue().jobs.iter().any(|j| j.entry.id == entry.id) {
            return Err(AppError::new(ErrorCode::InvalidInput, format!("{} is being downloaded.", entry.name))
                .with_hint("Cancel the download first."));
        }
        // Renaming works for the whole folder or not at all, so a model in use stays complete.
        self.retire(entry)?;
        for folder in [self.partial_folder(entry), self.retired_folder(entry)] {
            remove_folder(&folder).map_err(|e| disk_error(&e, &format!("{} could not be deleted", entry.name)))?;
        }
        Ok(())
    }

    fn entry(&self, id: &str) -> AppResult<&'static CatalogEntry> {
        self.catalog
            .iter()
            .find(|e| e.id == id)
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, format!("LINGUA does not know a model named \"{id}\".")))
    }

    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn model_folder(&self, entry: &CatalogEntry) -> PathBuf {
        self.root.join(entry.id)
    }

    fn partial_folder(&self, entry: &CatalogEntry) -> PathBuf {
        self.root.join(format!("{}.partial", entry.id))
    }

    fn retired_folder(&self, entry: &CatalogEntry) -> PathBuf {
        self.root.join(format!("{}.deleted", entry.id))
    }

    fn is_complete(&self, entry: &CatalogEntry) -> bool {
        let folder = self.model_folder(entry);
        Manifest::read(&folder).is_some_and(|m| m == Manifest::of(entry))
            && entry.files.iter().all(|f| fs::metadata(folder.join(f.path)).is_ok_and(|m| m.len() == f.size))
    }

    /// Moves an installed model out of the way. Fails without any change while a file is in use.
    fn retire(&self, entry: &CatalogEntry) -> AppResult<()> {
        let folder = self.model_folder(entry);
        if !folder.exists() {
            return Ok(());
        }
        let retired = self.retired_folder(entry);
        remove_folder(&retired)
            .and_then(|()| rename_folder(&folder, &retired, Duration::from_millis(500)))
            .map_err(|e| disk_error(&e, &format!("{} could not be deleted", entry.name)))
    }

    async fn run_queue(self: Arc<Self>) {
        while let Some((entry, stop)) = self.next_job() {
            let result = self.install(entry, &stop).await;
            let (state, error) = match result {
                Ok(()) => (DownloadState::Installed, None),
                Err(e) if e.is_cancelled() => (DownloadState::Cancelled, None),
                Err(e) => {
                    tracing::warn!(model = entry.id, code = ?e.code, hint = ?e.hint, "{e}");
                    (DownloadState::Failed, Some(e))
                }
            };
            if state == DownloadState::Cancelled {
                let partial = self.partial_folder(entry);
                let removed =
                    blocking(move || remove_folder(&partial).map_err(|e| disk_error(&e, "Cleaning up failed")));
                if let Err(e) = removed.await {
                    tracing::warn!(model = entry.id, hint = ?e.hint, "a cancelled download could not be removed");
                }
            }
            let finished = self.queue().jobs.pop_front();
            if let Some(Job { mut progress, report, .. }) = finished {
                if state == DownloadState::Installed {
                    progress.downloaded_bytes = progress.total_bytes;
                }
                report(DownloadProgress { state, error, bytes_per_second: 0, ..progress });
            }
        }
    }

    fn next_job(&self) -> Option<(&'static CatalogEntry, CancellationToken)> {
        let mut queue = self.queue();
        let next = queue.jobs.front_mut().filter(|job| job.announced).map(|job| {
            job.started = true;
            (job.entry, job.stop.clone())
        });
        queue.running = next.is_some();
        next
    }

    /// Reports the running download, if something changed.
    fn update(&self, state: DownloadState, downloaded_bytes: u64, bytes_per_second: u64) {
        if let Some((report, progress)) = self.record(state, downloaded_bytes, bytes_per_second) {
            report(progress);
        }
    }

    fn record(
        &self,
        state: DownloadState,
        downloaded_bytes: u64,
        bytes_per_second: u64,
    ) -> Option<(ProgressFn, DownloadProgress)> {
        let mut queue = self.queue();
        let job = queue.jobs.front_mut()?;
        let progress = DownloadProgress { state, downloaded_bytes, bytes_per_second, ..job.progress.clone() };
        let changed = progress != job.progress;
        job.progress = progress.clone();
        changed.then(|| (job.report.clone(), progress))
    }

    async fn install(self: &Arc<Self>, entry: &'static CatalogEntry, stop: &CancellationToken) -> AppResult<()> {
        self.update(DownloadState::Downloading, 0, 0);
        let (store, token) = (self.clone(), stop.clone());
        let Some(plan) = blocking(move || store.plan(entry, &token)).await? else { return Ok(()) };
        let loaded = self.load(&plan, stop).await;
        // For the event that ends a failed download.
        self.record(DownloadState::Downloading, plan.loaded(), 0);
        loaded?;
        self.update(DownloadState::Verifying, plan.loaded(), 0);
        let (store, token) = (self.clone(), stop.clone());
        blocking(move || store.finish(entry, plan, &token)).await
    }

    /// Loads everything that is missing and reports the progress.
    async fn load(self: &Arc<Self>, plan: &Plan, stop: &CancellationToken) -> AppResult<()> {
        let transfer = async {
            for part in plan.parts.iter().filter(|p| p.has_gaps()) {
                self.fetch(part, stop).await?;
            }
            Ok(())
        };
        tokio::pin!(transfer);
        let mut meter = SpeedMeter::new(plan.loaded());
        let mut tick = tokio::time::interval(self.rules.report_every);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                result = &mut transfer => return result,
                _ = tick.tick() => {
                    let loaded = plan.loaded();
                    self.update(DownloadState::Downloading, loaded, meter.speed(loaded));
                }
            }
        }
    }

    /// Looks at what an earlier attempt left behind and prepares the files. `None` when the model is installed.
    fn plan(&self, entry: &'static CatalogEntry, stop: &CancellationToken) -> AppResult<Option<Plan>> {
        if self.is_complete(entry) {
            return Ok(None);
        }
        let write_error = |e: io::Error| disk_error(&e, "The download could not be saved");
        let folder = self.partial_folder(entry);
        let manifest = Manifest::of(entry);
        if Manifest::read(&folder).is_none_or(|m| m != manifest) {
            // Nothing, or parts of another revision.
            remove_folder(&folder).map_err(write_error)?;
        }
        fs::create_dir_all(&folder).map_err(write_error)?;

        let mut found = vec![];
        for file in entry.files {
            found.push(find_blocks(&folder.join(file.path), file, self.rules.block, stop).map_err(write_error)?);
            if stop.is_cancelled() {
                return Err(AppError::cancelled());
            }
        }
        if found.iter().flatten().flatten().any(Option::is_none) {
            // A file gets its full length at the start, so only files that do not exist yet need space.
            let present: u64 =
                entry.files.iter().filter_map(|f| fs::metadata(folder.join(f.path)).ok()).map(|m| m.len()).sum();
            let needed = entry.download_bytes().saturating_sub(present) + DISK_RESERVE;
            let free = (self.rules.free_space)(&folder).map_err(write_error)?;
            if free < needed {
                return Err(AppError::new(
                    ErrorCode::NotEnoughDiskSpace,
                    format!("There is not enough free disk space for {}.", entry.name),
                )
                .with_hint(format!("Free at least {} more and try again.", size_text(needed - free))));
            }
        }
        manifest.write(&folder).map_err(write_error)?;
        let mut plan = Plan { ready: 0, parts: vec![] };
        for (file, found) in entry.files.iter().zip(found) {
            match found {
                None => plan.ready += file.size,
                Some(blocks) => {
                    let part = Part::open(folder.join(file.path), file, self.rules.block, &blocks);
                    plan.parts.push(Arc::new(part.map_err(write_error)?));
                }
            }
        }
        Ok(Some(plan))
    }

    /// Loads the missing blocks of one file.
    async fn fetch(self: &Arc<Self>, part: &Arc<Part>, stop: &CancellationToken) -> AppResult<()> {
        let mut connections = self.rules.connections;
        loop {
            match self.fetch_with(connections, part, stop).await {
                Err(Trouble::NoRanges) => {
                    // This server sends only whole files. One connection reads it from the start.
                    part.restart_as_whole();
                    connections = 1;
                }
                Err(Trouble::Error { error, .. }) => return Err(error),
                Ok(()) => return Ok(()),
            }
        }
    }

    async fn fetch_with(
        self: &Arc<Self>,
        connections: usize,
        part: &Arc<Part>,
        stop: &CancellationToken,
    ) -> Result<(), Trouble> {
        let halt = stop.child_token();
        let mut workers = JoinSet::new();
        for _ in 0..connections {
            let (store, part, halt) = (self.clone(), part.clone(), halt.clone());
            workers.spawn(async move {
                while let Some(run) = part.claim(store.rules.blocks_per_request) {
                    store.fetch_run(&part, run, &halt).await?;
                }
                Ok(())
            });
        }
        // All workers end before this returns, so that nothing writes to the files any more.
        let mut result = Ok(());
        while let Some(worker) = workers.join_next().await {
            let outcome =
                worker.unwrap_or_else(|e| Err(AppError::internal(format!("The download stopped: {e}")).into()));
            if result.is_ok() && outcome.is_err() {
                halt.cancel();
                result = outcome;
            }
        }
        result
    }

    /// Loads neighbouring blocks with one request. A connection that breaks off is replaced and continues at
    /// the same byte.
    async fn fetch_run(&self, part: &Arc<Part>, run: Range<usize>, stop: &CancellationToken) -> Result<(), Trouble> {
        let mut position = Position { block: run.start, buffer: vec![] };
        let mut failures = 0;
        loop {
            let before = part.offset_of(&position);
            let (error, wait) = match self.read(part, &mut position, run.end, stop).await {
                Ok(()) => return Ok(()),
                Err(Trouble::Error { error, wait }) => (error, wait),
                Err(trouble) => return Err(trouble),
            };
            failures = if part.offset_of(&position) > before { 1 } else { failures + 1 };
            if !error.retryable || failures > MAX_FAILURES {
                return Err(error.into());
            }
            tracing::debug!(file = part.file.path, failures, "{error}");
            let pause = wait.unwrap_or(self.rules.first_pause * 2_u32.pow(failures - 1)).min(MAX_PAUSE);
            unless(stop, tokio::time::sleep(pause)).await?;
        }
    }

    /// Reads one response into the file until block `end` is reached.
    async fn read(
        &self,
        part: &Arc<Part>,
        position: &mut Position,
        end: usize,
        stop: &CancellationToken,
    ) -> Result<(), Trouble> {
        let start = part.offset_of(position);
        let mut response = unless(stop, self.request(part, start..part.block_start(end))).await??;
        // A whole file starts at its first byte, whatever was asked for.
        let mut skip = if response.status() == StatusCode::OK { start } else { 0 };
        let mut deadline = tokio::time::Instant::now() + self.rules.stall;
        let mut in_window = 0;
        loop {
            let data = match unless(stop, tokio::time::timeout_at(deadline, response.chunk())).await? {
                Ok(data) => data.map_err(|e| transport_error(&e))?,
                Err(_) if in_window >= self.rules.stall_bytes => {
                    deadline = tokio::time::Instant::now() + self.rules.stall;
                    in_window = 0;
                    continue;
                }
                Err(_) => return Err(interrupted(ErrorCode::Timeout, "The download server stopped sending.").into()),
            };
            let Some(data) = data else {
                return Err(interrupted(ErrorCode::DownloadFailed, "The download broke off.").into());
            };
            in_window += data.len();
            let skipped = skip.min(data.len() as u64);
            skip -= skipped;
            let mut data = &data[skipped as usize..];
            while !data.is_empty() {
                let room = part.block_len(position.block) - position.buffer.len();
                let (now, later) = data.split_at(room.min(data.len()));
                position.buffer.extend_from_slice(now);
                part.received.fetch_add(now.len() as u64, Ordering::Relaxed);
                data = later;
                if now.len() < room {
                    break;
                }
                let (target, block, bytes) = (part.clone(), position.block, std::mem::take(&mut position.buffer));
                blocking(move || {
                    target.store(block, &bytes).map_err(|e| disk_error(&e, "The download could not be saved"))
                })
                .await?;
                position.block += 1;
                if position.block == end {
                    return Ok(());
                }
            }
        }
    }

    /// Asks for a range and makes sure that the answer is about the expected file.
    async fn request(&self, part: &Part, range: Range<u64>) -> Result<Response, Trouble> {
        let request =
            self.client.get(part.file.url).header(header::RANGE, format!("bytes={}-{}", range.start, range.end - 1));
        let response = tokio::time::timeout(self.rules.stall * 2, request.send())
            .await
            .map_err(|_| interrupted(ErrorCode::Timeout, "The download server did not answer in time."))?
            .map_err(|e| transport_error(&e))?;
        let status = response.status();
        let wrong_file = || {
            AppError::new(ErrorCode::DownloadFailed, "The download server sent something else than the model.")
                .with_hint("If this network needs a sign-in, open a web page first. Otherwise update LINGUA.")
                .retryable(false)
        };
        match status {
            StatusCode::PARTIAL_CONTENT => {
                let sent = response.headers().get(header::CONTENT_RANGE).and_then(|v| v.to_str().ok());
                if sent.and_then(content_range) != Some((range.start, part.file.size)) {
                    return Err(wrong_file().into());
                }
                Ok(response)
            }
            StatusCode::OK => {
                if response.content_length().is_some_and(|l| l != part.file.size) {
                    return Err(wrong_file().into());
                }
                let expected = part.whole.load(Ordering::Relaxed) || range == (0..part.file.size);
                if expected { Ok(response) } else { Err(Trouble::NoRanges) }
            }
            _ => {
                let temporary = status.is_server_error() || matches!(status.as_u16(), 408 | 429);
                let error = AppError::new(ErrorCode::DownloadFailed, "The download server refused the request.")
                    .with_hint(match temporary {
                        true => format!("Try again later. ({status})"),
                        false => format!("The model may have moved. Look for an update of LINGUA. ({status})"),
                    })
                    .retryable(temporary);
                Err(Trouble::Error { error, wait: retry_after(&response) })
            }
        }
    }

    /// Verifies the files and puts the model in its place.
    fn finish(&self, entry: &CatalogEntry, plan: Plan, stop: &CancellationToken) -> AppResult<()> {
        let write_error = |e: io::Error| disk_error(&e, "The download could not be saved");
        for part in &plan.parts {
            // Otherwise a power cut could leave an installed model with holes.
            part.data.sync_all().map_err(write_error)?;
            let hash = hash_file(&part.path, stop).map_err(write_error)?.ok_or_else(AppError::cancelled)?;
            let damaged = hash != part.file.sha256;
            if damaged {
                fs::remove_file(&part.path).map_err(write_error)?;
            }
            fs::remove_file(journal_path(&part.path)).map_err(write_error)?;
            if damaged {
                return Err(AppError::new(
                    ErrorCode::ChecksumMismatch,
                    format!("A file of {} arrived damaged and was deleted.", entry.name),
                )
                .with_hint(
                    "Download it again. If this happens every time, a proxy or a virus scanner may change the file.",
                ));
            }
        }
        // A folder with open files cannot be renamed.
        drop(plan);
        self.retire(entry)?;
        rename_folder(&self.partial_folder(entry), &self.model_folder(entry), Duration::from_secs(10))
            .map_err(write_error)?;
        if let Err(error) = remove_folder(&self.retired_folder(entry)) {
            tracing::warn!(model = entry.id, %error, "the old revision could not be removed");
        }
        Ok(())
    }
}

enum Trouble {
    /// The server ignores range requests.
    NoRanges,
    /// Worth another attempt when the error is retryable.
    Error { error: AppError, wait: Option<Duration> },
}

impl From<AppError> for Trouble {
    fn from(error: AppError) -> Self {
        Self::Error { error, wait: None }
    }
}

/// Where a request stands: a block, and what has arrived of it.
struct Position {
    block: usize,
    buffer: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq)]
enum Block {
    Missing,
    Claimed,
    Done,
}

/// What a download has to do.
struct Plan {
    /// Bytes of the files that an earlier attempt has completed and verified.
    ready: u64,
    parts: Vec<Arc<Part>>,
}

impl Plan {
    fn loaded(&self) -> u64 {
        self.ready + self.parts.iter().map(|p| p.received.load(Ordering::Relaxed)).sum::<u64>()
    }
}

/// Hashes of the finished blocks of a file.
type Blocks = Vec<Option<String>>;

/// One file while it is loaded.
struct Part {
    file: &'static ModelFile,
    path: PathBuf,
    block: u64,
    data: File,
    journal: Mutex<File>,
    blocks: Mutex<Vec<Block>>,
    received: AtomicU64,
    /// The server ignores ranges, so one request has to load everything from the first gap on.
    whole: AtomicBool,
}

impl Part {
    fn open(path: PathBuf, file: &'static ModelFile, block: u64, found: &Blocks) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let data = File::options().read(true).write(true).create(true).truncate(false).open(&path)?;
        data.set_len(file.size)?;
        let mut journal = journal_header(file, block);
        for (i, hash) in found.iter().enumerate() {
            journal.extend(hash.iter().map(|h| format!("{i} {h}\n")));
        }
        // Replaced in one step, because a journal that is cut short would lose finished blocks.
        let (target, fresh) = (journal_path(&path), path.with_added_extension("new"));
        fs::write(&fresh, journal)?;
        fs::rename(&fresh, &target)?;
        let part = Self {
            file,
            block,
            data,
            journal: Mutex::new(File::options().append(true).open(target)?),
            blocks: Mutex::new(found.iter().map(|b| if b.is_some() { Block::Done } else { Block::Missing }).collect()),
            received: AtomicU64::new(0),
            whole: AtomicBool::new(false),
            path,
        };
        part.count_done(&part.blocks());
        Ok(part)
    }

    fn blocks(&self) -> MutexGuard<'_, Vec<Block>> {
        self.blocks.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn block_start(&self, block: usize) -> u64 {
        (block as u64 * self.block).min(self.file.size)
    }

    fn block_len(&self, block: usize) -> usize {
        (self.block_start(block + 1) - self.block_start(block)) as usize
    }

    fn offset_of(&self, position: &Position) -> u64 {
        self.block_start(position.block) + position.buffer.len() as u64
    }

    fn has_gaps(&self) -> bool {
        self.blocks().iter().any(|b| *b != Block::Done)
    }

    /// Takes the next missing blocks that lie side by side.
    fn claim(&self, limit: usize) -> Option<Range<usize>> {
        let mut blocks = self.blocks();
        let start = blocks.iter().position(|b| *b == Block::Missing)?;
        let limit = if self.whole.load(Ordering::Relaxed) { usize::MAX } else { limit };
        let len = blocks[start..].iter().take(limit).take_while(|b| **b == Block::Missing).count();
        blocks[start..start + len].fill(Block::Claimed);
        Some(start..start + len)
    }

    fn store(&self, block: usize, bytes: &[u8]) -> io::Result<()> {
        let mut at = self.block_start(block);
        let mut rest = bytes;
        while !rest.is_empty() {
            let written = self.data.seek_write(rest, at)?;
            if written == 0 {
                return Err(io::ErrorKind::WriteZero.into());
            }
            at += written as u64;
            rest = &rest[written..];
        }
        // The block comes first. A journal line without its block would only cost a second download.
        let line = format!("{block} {}\n", hex(&Sha256::digest(bytes)));
        self.journal.lock().unwrap_or_else(|e| e.into_inner()).write_all(line.as_bytes())?;
        self.blocks()[block] = Block::Done;
        Ok(())
    }

    fn restart_as_whole(&self) {
        self.whole.store(true, Ordering::Relaxed);
        let mut blocks = self.blocks();
        if let Some(gap) = blocks.iter().position(|b| *b != Block::Done) {
            blocks[gap..].fill(Block::Missing);
        }
        self.count_done(&blocks);
    }

    fn count_done(&self, blocks: &[Block]) {
        let done = (0..blocks.len()).filter(|i| blocks[*i] == Block::Done).map(|i| self.block_len(i) as u64).sum();
        self.received.store(done, Ordering::Relaxed);
    }
}

fn journal_path(file: &Path) -> PathBuf {
    file.with_added_extension(JOURNAL_EXTENSION)
}

fn journal_header(file: &ModelFile, block: u64) -> String {
    format!("{} {} {block}\n", file.sha256, file.size)
}

/// Checks what is left of an earlier attempt. Nothing is trusted without its hash.
/// `None` means that the file is complete.
fn find_blocks(path: &Path, file: &ModelFile, block: u64, stop: &CancellationToken) -> io::Result<Option<Blocks>> {
    let nothing = vec![None; file.size.div_ceil(block) as usize];
    if !fs::metadata(path).is_ok_and(|m| m.len() == file.size) {
        return Ok(Some(nothing));
    }
    let Ok(journal) = fs::read_to_string(journal_path(path)) else {
        // The journal is removed after a file was verified.
        let complete = hash_file(path, stop)?.is_some_and(|h| h == file.sha256);
        return Ok(if complete { None } else { Some(nothing) });
    };
    let Some(lines) = journal.strip_prefix(&journal_header(file, block)) else { return Ok(Some(nothing)) };
    let mut found = nothing;
    for (index, hash) in lines.lines().filter_map(|l| l.split_once(' ')) {
        if let Some(slot) = index.parse().ok().and_then(|i: usize| found.get_mut(i)) {
            *slot = Some(hash.to_owned());
        }
    }
    let data = File::open(path)?;
    let mut buffer = vec![];
    for (i, slot) in found.iter_mut().enumerate() {
        let Some(hash) = slot else { continue };
        if stop.is_cancelled() {
            break;
        }
        let start = i as u64 * block;
        buffer.resize(block.min(file.size - start) as usize, 0);
        read_at(&data, &mut buffer, start)?;
        if hex(&Sha256::digest(&buffer)) != *hash {
            *slot = None;
        }
    }
    Ok(Some(found))
}

fn read_at(file: &File, mut buffer: &mut [u8], mut at: u64) -> io::Result<()> {
    while !buffer.is_empty() {
        let read = file.seek_read(buffer, at)?;
        if read == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        at += read as u64;
        buffer = &mut buffer[read..];
    }
    Ok(())
}

/// `None` when stopped.
fn hash_file(path: &Path, stop: &CancellationToken) -> io::Result<Option<String>> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        if stop.is_cancelled() {
            return Ok(None);
        }
        match file.read(&mut buffer)? {
            0 => return Ok(Some(hex(&hasher.finalize()))),
            n => hasher.update(&buffer[..n]),
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Says which files belong to an installed model. Another revision has another manifest.
#[derive(Serialize, Deserialize, PartialEq)]
struct Manifest {
    revision: String,
    files: Vec<ManifestFile>,
}

#[derive(Serialize, Deserialize, PartialEq)]
struct ManifestFile {
    path: String,
    size: u64,
    sha256: String,
}

impl Manifest {
    fn of(entry: &CatalogEntry) -> Self {
        let file = |f: &ModelFile| ManifestFile { path: f.path.into(), size: f.size, sha256: f.sha256.into() };
        Self { revision: entry.revision.into(), files: entry.files.iter().map(file).collect() }
    }

    fn read(folder: &Path) -> Option<Self> {
        serde_json::from_slice(&fs::read(folder.join(MANIFEST)).ok()?).ok()
    }

    fn write(&self, folder: &Path) -> io::Result<()> {
        fs::write(folder.join(MANIFEST), serde_json::to_vec_pretty(self)?)
    }
}

/// Bytes per second over the last seconds.
struct SpeedMeter(VecDeque<(Instant, u64)>);

impl SpeedMeter {
    const WINDOW: Duration = Duration::from_secs(4);

    fn new(loaded: u64) -> Self {
        Self(VecDeque::from([(Instant::now(), loaded)]))
    }

    fn speed(&mut self, loaded: u64) -> u64 {
        let now = Instant::now();
        self.0.push_back((now, loaded));
        while self.0.len() > 2 && now - self.0[0].0 > Self::WINDOW {
            self.0.pop_front();
        }
        let (since, before) = self.0[0];
        let seconds = (now - since).as_secs_f64();
        if seconds > 0.0 { (loaded.saturating_sub(before) as f64 / seconds) as u64 } else { 0 }
    }
}

/// The result of `work`, unless it is stopped before.
async fn unless<T>(stop: &CancellationToken, work: impl Future<Output = T>) -> AppResult<T> {
    stop.run_until_cancelled(work).await.ok_or_else(AppError::cancelled)
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|e| Err(AppError::internal(format!("The download stopped unexpectedly: {e}"))))
}

/// First byte and full size from "bytes 0-99/1234".
fn content_range(value: &str) -> Option<(u64, u64)> {
    let (range, size) = value.strip_prefix("bytes ")?.split_once('/')?;
    Some((range.split_once('-')?.0.trim().parse().ok()?, size.trim().parse().ok()?))
}

fn retry_after(response: &Response) -> Option<Duration> {
    let seconds = response.headers().get(header::RETRY_AFTER)?.to_str().ok()?.trim().parse().ok()?;
    Some(Duration::from_secs(seconds))
}

/// The cause stays out of the text, because it can contain the signed address of a mirror.
/// Only what Windows says about an encrypted connection has no address in it.
fn transport_error(error: &reqwest::Error) -> AppError {
    if let Some(reason) = tls_error(error) {
        AppError::new(ErrorCode::DownloadFailed, "The secure connection to the download server failed.").with_hint(
            format!("Check the date of this computer. A virus scanner can also be the cause. Windows says: {reason}"),
        )
    } else if error.is_timeout() {
        interrupted(ErrorCode::Timeout, "The download server did not answer in time.")
    } else if error.is_connect() || error.is_request() {
        interrupted(ErrorCode::Offline, "The download server cannot be reached.")
    } else {
        interrupted(ErrorCode::DownloadFailed, "The download broke off.")
    }
}

/// A problem of the connection. All these codes are worth another attempt.
fn interrupted(code: ErrorCode, message: &str) -> AppError {
    AppError::new(code, message)
        .with_hint("Check the internet connection and try again. The download continues where it stopped.")
}

const ERROR_ACCESS_DENIED: i32 = 5;
const ERROR_SHARING_VIOLATION: i32 = 32;

fn is_in_use(error: &io::Error) -> bool {
    // Windows reports a folder with an open file as "access denied".
    matches!(error.raw_os_error(), Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION))
}

fn disk_error(error: &io::Error, what: &str) -> AppError {
    if error.kind() == io::ErrorKind::StorageFull {
        return AppError::new(ErrorCode::NotEnoughDiskSpace, format!("{what}, because the disk is full."))
            .with_hint("Free some space and try again.");
    }
    if is_in_use(error) {
        return AppError::internal(format!("{what}, because a file is in use."))
            .with_hint("Stop the translation and close programs that use the model folder, then try again.")
            .retryable(true);
    }
    AppError::internal(format!("{what}.")).with_hint(format!("Windows reports: {error}"))
}

/// Virus scanners open new files for a moment, so a refusal is tried again for a while.
fn rename_folder(from: &Path, to: &Path, patience: Duration) -> io::Result<()> {
    let started = Instant::now();
    loop {
        match fs::rename(from, to) {
            Err(e) if is_in_use(&e) && started.elapsed() < patience => std::thread::sleep(Duration::from_millis(50)),
            result => return result,
        }
    }
}

fn remove_folder(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn free_space(folder: &Path) -> io::Result<u64> {
    let mut free = 0;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(folder), Some(&mut free), None, None) }?;
    Ok(free)
}

/// "1.3 GB" or "28 MB", counted like the download pages do.
fn size_text(bytes: u64) -> String {
    let mb = bytes as f64 / 1e6;
    if mb >= 1000.0 { format!("{:.1} GB", mb / 1000.0) } else { format!("{:.0} MB", mb.max(1.0)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingua_types::LocalModelKind;
    use std::sync::atomic::AtomicUsize;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

    const BLOCK: u64 = 1_000;

    fn rules() -> Rules {
        Rules {
            connections: 3,
            block: BLOCK,
            blocks_per_request: 2,
            // On a busy computer even an answer from this computer takes a while.
            stall: Duration::from_secs(30),
            stall_bytes: 10,
            first_pause: Duration::from_millis(5),
            report_every: Duration::from_millis(20),
            free_space: |_| Ok(u64::MAX),
        }
    }

    /// Bytes without a period, so that a block at the wrong place is noticed.
    fn content(len: usize) -> Vec<u8> {
        (0..len as u32).flat_map(|i| i.wrapping_mul(2_654_435_761).to_be_bytes()).take(len).collect()
    }

    fn leak(text: String) -> &'static str {
        text.leak()
    }

    fn file(server: &str, path: &'static str, bytes: &[u8]) -> ModelFile {
        let url = leak(format!("{server}/{path}"));
        ModelFile { path, url, size: bytes.len() as u64, sha256: leak(hex(&Sha256::digest(bytes))) }
    }

    fn entry(id: &'static str, revision: &'static str, files: Vec<ModelFile>) -> CatalogEntry {
        CatalogEntry {
            id,
            kind: LocalModelKind::Recognition,
            name: "Test model",
            description: "",
            languages: &[],
            license: "",
            license_url: "",
            source_url: "",
            speed: 1,
            quality: 1,
            recommended: false,
            revision,
            files: files.leak(),
        }
    }

    /// Removed when the test ends.
    struct TempFolder(PathBuf);

    impl TempFolder {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let name = format!("lingua-models-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
            let folder = std::env::temp_dir().join(name);
            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        fn store(&self, entries: &[CatalogEntry], rules: Rules) -> Arc<ModelStore> {
            ModelStore::with_rules(self.0.clone(), download_client().unwrap(), entries.to_vec().leak(), rules)
        }
    }

    impl Drop for TempFolder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    type Events = Arc<Mutex<Vec<DownloadProgress>>>;

    fn start(store: &Arc<ModelStore>, ids: &[&str]) -> Events {
        let events = Events::default();
        let sink = events.clone();
        let ids: Vec<String> = ids.iter().map(|i| (*i).into()).collect();
        store.download(&ids, Arc::new(move |p| sink.lock().unwrap().push(p))).unwrap();
        events
    }

    async fn until(what: &str, condition: impl Fn() -> bool) {
        for _ in 0..2_000 {
            if condition() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        panic!("timed out waiting: {what}");
    }

    async fn finished(store: &Arc<ModelStore>, events: &Events) -> DownloadProgress {
        until("the queue is empty", || store.active().is_empty()).await;
        let ended = |p: &DownloadProgress| {
            matches!(p.state, DownloadState::Installed | DownloadState::Failed | DownloadState::Cancelled)
        };
        until("the last event", || events.lock().unwrap().last().is_some_and(ended)).await;
        events.lock().unwrap().last().cloned().unwrap()
    }

    async fn download(store: &Arc<ModelStore>, id: &str) -> DownloadProgress {
        let events = start(store, &[id]);
        finished(store, &events).await
    }

    fn states(events: &Events) -> Vec<(String, DownloadState)> {
        let mut states: Vec<_> = events.lock().unwrap().iter().map(|p| (p.model_id.clone(), p.state)).collect();
        states.dedup();
        states
    }

    /// Serves one file with ranges, as the real hosts do.
    struct Ranges(Vec<u8>);

    impl Respond for Ranges {
        fn respond(&self, request: &Request) -> ResponseTemplate {
            let (from, to) = range_of(request.headers.get("range").unwrap().to_str().unwrap());
            ResponseTemplate::new(206)
                .insert_header("content-range", format!("bytes {from}-{to}/{}", self.0.len()))
                .set_body_bytes(&self.0[from..=to])
        }
    }

    fn range_of(value: &str) -> (usize, usize) {
        let (from, to) = value.trim().strip_prefix("bytes=").unwrap().split_once('-').unwrap();
        (from.parse().unwrap(), to.parse().unwrap())
    }

    async fn serve(server: &MockServer, name: &str, response: impl Respond + 'static) {
        Mock::given(method("GET")).and(path(format!("/{name}"))).respond_with(response).mount(server).await;
    }

    /// Bytes that the server was asked for.
    async fn requested(server: &MockServer) -> usize {
        let requests = server.received_requests().await.unwrap();
        requests.iter().map(|r| range_of(r.headers["range"].to_str().unwrap())).map(|(from, to)| to + 1 - from).sum()
    }

    /// What the raw server does with one connection.
    #[derive(Clone, Copy, PartialEq)]
    enum Fault {
        /// Closes the connection after this many bytes of the body.
        CutAfter(usize),
        /// Sends this many bytes and then nothing more.
        HangAfter(usize),
        None,
    }

    /// A server that breaks off in the middle of an answer, which `wiremock` cannot do.
    /// `fault` gets the number of the request and its first byte.
    async fn faulty_server(body: Vec<u8>, fault: impl Fn(usize, usize) -> Fault + Send + 'static) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let mut number = 0;
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut head = vec![];
                while !head.ends_with(b"\r\n\r\n") {
                    head.push(socket.read_u8().await.unwrap());
                }
                let head = String::from_utf8(head).unwrap().to_lowercase();
                let (from, to) = range_of(head.lines().find_map(|l| l.strip_prefix("range:")).unwrap());
                let part = body[from..=to].to_vec();
                let answer = format!(
                    "HTTP/1.1 206 Partial Content\r\nconnection: close\r\ncontent-length: {}\r\ncontent-range: bytes {from}-{to}/{}\r\n\r\n",
                    part.len(),
                    body.len()
                );
                let fault = fault(number, from);
                number += 1;
                tokio::spawn(async move {
                    let sent = match fault {
                        Fault::CutAfter(n) | Fault::HangAfter(n) => n.min(part.len()),
                        Fault::None => part.len(),
                    };
                    let _ = socket.write_all(answer.as_bytes()).await;
                    let _ = socket.write_all(&part[..sent]).await;
                    let _ = socket.flush().await;
                    if let Fault::HangAfter(_) = fault {
                        tokio::time::sleep(Duration::from_secs(60)).await;
                    }
                });
            }
        });
        address
    }

    fn installed_bytes(store: &ModelStore, id: &str, path: &str) -> Vec<u8> {
        fs::read(store.folder(id).unwrap().join(path)).unwrap()
    }

    #[tokio::test]
    async fn a_model_is_downloaded_verified_and_installed() {
        let (server, folder) = (MockServer::start().await, TempFolder::new());
        let (large, small) = (content(10_500), content(30));
        serve(&server, "model.onnx", Ranges(large.clone())).await;
        serve(&server, "tokenizer/vocab.json", Ranges(small.clone())).await;
        let files =
            vec![file(&server.uri(), "model.onnx", &large), file(&server.uri(), "tokenizer/vocab.json", &small)];
        let store = folder.store(&[entry("a", "1", files)], rules());
        let missing = store.folder("a").unwrap_err();
        assert_eq!(missing.code, ErrorCode::ModelNotInstalled);
        assert!(missing.hint.unwrap().contains("1 MB"));

        let events = start(&store, &["a"]);
        let last = finished(&store, &events).await;
        assert_eq!((last.state, last.error), (DownloadState::Installed, None));
        assert_eq!((last.downloaded_bytes, last.total_bytes), (10_530, 10_530));
        let order =
            [DownloadState::Queued, DownloadState::Downloading, DownloadState::Verifying, DownloadState::Installed];
        assert_eq!(states(&events).into_iter().map(|s| s.1).collect::<Vec<_>>(), order);
        let loaded: Vec<_> = events.lock().unwrap().iter().map(|p| p.downloaded_bytes).collect();
        assert!(loaded.is_sorted(), "{loaded:?}");

        assert!(store.is_installed("a") && store.list()[0].installed);
        assert_eq!(installed_bytes(&store, "a", "model.onnx"), large);
        assert_eq!(installed_bytes(&store, "a", "tokenizer/vocab.json"), small);
        let mut names: Vec<_> =
            fs::read_dir(store.folder("a").unwrap()).unwrap().map(|e| e.unwrap().file_name()).collect();
        names.sort();
        assert_eq!(names, ["model.json", "model.onnx", "tokenizer"]);
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
        assert_eq!(requested(&server).await, 10_530);

        // Nothing is loaded a second time.
        assert_eq!(download(&store, "a").await.state, DownloadState::Installed);
        assert_eq!(requested(&server).await, 10_530);
    }

    #[tokio::test]
    async fn redirects_are_followed() {
        let (server, folder, body) = (MockServer::start().await, TempFolder::new(), content(2_500));
        serve(&server, "m", ResponseTemplate::new(302).insert_header("location", "/mirror")).await;
        serve(&server, "mirror", Ranges(body.clone())).await;
        let store = folder.store(&[entry("a", "1", vec![file(&server.uri(), "m", &body)])], rules());
        assert_eq!(download(&store, "a").await.state, DownloadState::Installed);
    }

    #[tokio::test]
    async fn a_broken_connection_continues_at_the_same_byte() {
        let (folder, body) = (TempFolder::new(), content(10_500));
        let starts = Arc::new(Mutex::new(vec![]));
        let seen = starts.clone();
        let server = faulty_server(body.clone(), move |number, from| {
            seen.lock().unwrap().push(from);
            if number < 4 { Fault::CutAfter(1_300) } else { Fault::None }
        })
        .await;
        let store = folder.store(&[entry("a", "1", vec![file(&server, "m", &body)])], rules());
        assert_eq!(download(&store, "a").await.state, DownloadState::Installed);
        assert_eq!(installed_bytes(&store, "a", "m"), body);
        assert!(starts.lock().unwrap().contains(&1_300), "{starts:?}");
    }

    #[tokio::test]
    async fn a_refused_encryption_is_not_a_missing_connection() {
        let server = MockServer::start().await;
        let request = download_client().unwrap().get(server.uri().replace("http:", "https:"));
        let error = transport_error(&request.send().await.unwrap_err());
        assert_eq!(error.message, "The secure connection to the download server failed.");
        assert!(error.retryable && error.hint.unwrap().contains("Windows says: "));
    }

    #[tokio::test]
    async fn a_connection_that_hangs_is_replaced() {
        let (folder, body) = (TempFolder::new(), content(6_000));
        let server =
            faulty_server(body.clone(), |number, _| if number == 1 { Fault::HangAfter(700) } else { Fault::None })
                .await;
        let stall = Duration::from_millis(150);
        let store = folder.store(&[entry("a", "1", vec![file(&server, "m", &body)])], Rules { stall, ..rules() });
        let started = Instant::now();
        assert_eq!(download(&store, "a").await.state, DownloadState::Installed);
        assert!(started.elapsed() >= stall);
        assert_eq!(installed_bytes(&store, "a", "m"), body);
    }

    #[tokio::test]
    async fn a_restarted_program_loads_only_the_rest_and_checks_what_it_finds() {
        let (folder, body) = (TempFolder::new(), content(20_000));
        // Everything from byte 10000 on fails, so the first half is left on the disk.
        let server =
            faulty_server(body.clone(), |_, from| if from >= 10_000 { Fault::CutAfter(0) } else { Fault::None }).await;
        let catalog = |server: &str| [entry("a", "1", vec![file(server, "m", &body)])];
        let failed = download(&folder.store(&catalog(&server), Rules { connections: 1, ..rules() }), "a").await;
        assert_eq!(failed.state, DownloadState::Failed);
        assert_eq!(failed.downloaded_bytes, 10_000);
        assert!(failed.error.unwrap().retryable);

        // Damage one finished block, and leave a journal line that was cut short.
        let partial = folder.0.join("a.partial");
        let data = File::options().write(true).open(partial.join("m")).unwrap();
        data.seek_write(b"damage", 3_500).unwrap();
        drop(data);
        let mut journal = File::options().append(true).open(partial.join("m.blocks")).unwrap();
        journal.write_all(b"12 abc").unwrap();
        drop(journal);

        let healthy = MockServer::start().await;
        serve(&healthy, "m", Ranges(body.clone())).await;
        let store = folder.store(&catalog(&healthy.uri()), rules());
        let left = store.interrupted();
        assert_eq!((left.len(), left[0].state, left[0].total_bytes), (1, DownloadState::Failed, 20_000));
        let events = start(&store, &["a"]);
        assert!(store.interrupted().is_empty(), "it goes on");
        assert_eq!(finished(&store, &events).await.state, DownloadState::Installed);
        assert!(store.interrupted().is_empty());
        assert_eq!(requested(&healthy).await, 11_000);
        assert_eq!(installed_bytes(&store, "a", "m"), body);
    }

    #[tokio::test]
    async fn a_file_with_the_wrong_hash_is_deleted_and_reported() {
        let (server, folder) = (MockServer::start().await, TempFolder::new());
        let (good, bad) = (content(3_000), vec![7; 3_000]);
        serve(&server, "good", Ranges(good.clone())).await;
        serve(&server, "bad", Ranges(bad)).await;
        let files = vec![file(&server.uri(), "good", &good), file(&server.uri(), "bad", &good)];
        let store = folder.store(&[entry("a", "1", files)], rules());
        let last = download(&store, "a").await;
        assert_eq!(last.state, DownloadState::Failed);
        assert_eq!(last.error.unwrap().code, ErrorCode::ChecksumMismatch);
        assert!(!store.is_installed("a"));
        let partial = folder.0.join("a.partial");
        assert!(partial.join("good").exists() && !partial.join("bad").exists() && !partial.join("bad.blocks").exists());

        // The good file is not loaded again, not even after another attempt that fails.
        server.reset().await;
        assert_eq!(download(&store, "a").await.downloaded_bytes, 3_000);
        server.reset().await;
        serve(&server, "bad", Ranges(good.clone())).await;
        assert_eq!(download(&store, "a").await.state, DownloadState::Installed);
        assert_eq!(requested(&server).await, 3_000);
    }

    #[tokio::test]
    async fn a_server_that_ignores_ranges_still_works() {
        let (server, folder, body) = (MockServer::start().await, TempFolder::new(), content(10_500));
        serve(&server, "m", ResponseTemplate::new(200).set_body_bytes(body.clone())).await;
        let store = folder.store(&[entry("a", "1", vec![file(&server.uri(), "m", &body)])], rules());
        let last = download(&store, "a").await;
        assert_eq!((last.state, last.downloaded_bytes), (DownloadState::Installed, 10_500));
        assert_eq!(installed_bytes(&store, "a", "m"), body);
        assert!(server.received_requests().await.unwrap().len() <= rules().connections + 1);
    }

    #[tokio::test]
    async fn a_sign_in_page_is_not_taken_for_a_model() {
        let (server, folder, body) = (MockServer::start().await, TempFolder::new(), content(5_000));
        serve(&server, "m", ResponseTemplate::new(200).set_body_string("<html>Please sign in</html>")).await;
        let store = folder.store(&[entry("a", "1", vec![file(&server.uri(), "m", &body)])], rules());
        let error = download(&store, "a").await.error.unwrap();
        assert_eq!(error.code, ErrorCode::DownloadFailed);
        assert!(error.hint.unwrap().contains("sign-in"));
    }

    #[tokio::test]
    async fn temporary_errors_are_retried_and_permanent_ones_are_not() {
        let (server, folder, body) = (MockServer::start().await, TempFolder::new(), content(500));
        Mock::given(path("/busy")).respond_with(ResponseTemplate::new(503)).up_to_n_times(2).mount(&server).await;
        serve(&server, "busy", Ranges(body.clone())).await;
        serve(&server, "gone", ResponseTemplate::new(404)).await;
        serve(&server, "down", ResponseTemplate::new(500)).await;
        let one = |id, name| entry(id, "1", vec![file(&server.uri(), name, &body)]);
        let store = folder.store(&[one("busy", "busy"), one("gone", "gone"), one("down", "down")], rules());
        assert_eq!(download(&store, "busy").await.state, DownloadState::Installed);
        assert!(!download(&store, "gone").await.error.unwrap().retryable);
        assert!(download(&store, "down").await.error.unwrap().retryable);
        let requests = server.received_requests().await.unwrap();
        let count = |name: &str| requests.iter().filter(|r| r.url.path() == name).count();
        assert_eq!((count("/busy"), count("/gone"), count("/down")), (3, 1, MAX_FAILURES as usize + 1));
    }

    #[tokio::test]
    async fn cancelling_stops_the_transfer_and_frees_the_disk() {
        let (folder, body) = (TempFolder::new(), content(20_000));
        let server = faulty_server(body.clone(), |_, _| Fault::HangAfter(1_500)).await;
        let one = |id| entry(id, "1", vec![file(&server, "m", &body)]);
        let store = folder.store(&[one("a"), one("b")], rules());
        let events = start(&store, &["a", "b"]);
        until("data arrives", || store.active()[0].downloaded_bytes > 0).await;
        assert!(folder.0.join("a.partial").exists());

        // The waiting one ends at once, without ever starting.
        store.cancel("b");
        assert_eq!(store.active().len(), 1);
        assert_eq!(states(&events).last().unwrap(), &("b".into(), DownloadState::Cancelled));

        let started = Instant::now();
        store.cancel("a");
        let last = finished(&store, &events).await;
        assert_eq!((last.model_id.as_str(), last.state, last.error), ("a", DownloadState::Cancelled, None));
        assert!(started.elapsed() < Duration::from_secs(1));
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
        store.cancel("a");
    }

    #[tokio::test]
    async fn cancelling_a_waiting_download_removes_the_part_of_an_earlier_attempt() {
        let (folder, body) = (TempFolder::new(), content(20_000));
        let server = faulty_server(body.clone(), |_, _| Fault::HangAfter(1_500)).await;
        let one = |id| entry(id, "1", vec![file(&server, "m", &body)]);
        let store = folder.store(&[one("a"), one("b")], rules());
        let part = folder.0.join("b.partial");
        fs::create_dir_all(&part).unwrap();
        fs::write(part.join("m"), &body).unwrap();

        start(&store, &["a", "b"]);
        store.cancel("b");
        assert!(!part.exists(), "the next download must not find it");
        until("the disk is free", || !folder.0.join("b.deleted").exists()).await;
        store.cancel("a");
        until("the queue is empty", || store.active().is_empty()).await;
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
    }

    #[tokio::test]
    async fn a_full_disk_is_noticed_before_the_download() {
        let (server, folder, body) = (MockServer::start().await, TempFolder::new(), content(3_000));
        let entries = [entry("a", "1", vec![file(&server.uri(), "m", &body)])];
        let full = Rules { free_space: |_| Ok(DISK_RESERVE + 2_999), ..rules() };
        let error = download(&folder.store(&entries, full), "a").await.error.unwrap();
        assert_eq!(error.code, ErrorCode::NotEnoughDiskSpace);
        assert!(server.received_requests().await.unwrap().is_empty());

        serve(&server, "m", Ranges(body)).await;
        let enough = Rules { free_space: |_| Ok(DISK_RESERVE + 3_000), ..rules() };
        assert_eq!(download(&folder.store(&entries, enough), "a").await.state, DownloadState::Installed);
    }

    #[tokio::test]
    async fn models_are_loaded_one_after_the_other() {
        let (server, folder, body) = (MockServer::start().await, TempFolder::new(), content(3_000));
        serve(&server, "m", Ranges(body.clone())).await;
        let one = |id| entry(id, "1", vec![file(&server.uri(), "m", &body)]);
        let store = folder.store(&[one("a"), one("b")], rules());
        let events = start(&store, &["b", "a", "b"]);
        assert_eq!(store.active().iter().map(|p| p.model_id.as_str()).collect::<Vec<_>>(), ["b", "a"]);
        finished(&store, &events).await;
        let order: Vec<_> = states(&events).into_iter().filter(|s| s.1 != DownloadState::Verifying).collect();
        let want = |id: &str, state| (id.to_owned(), state);
        assert_eq!(
            order,
            [
                want("b", DownloadState::Queued),
                want("a", DownloadState::Queued),
                want("b", DownloadState::Downloading),
                want("b", DownloadState::Installed),
                want("a", DownloadState::Downloading),
                want("a", DownloadState::Installed),
            ]
        );
        let unknown = store.download(&["a".into(), "c".into()], Arc::new(|_| {})).unwrap_err();
        assert_eq!(unknown.code, ErrorCode::NotFound);
        assert!(store.active().is_empty());
    }

    #[tokio::test]
    async fn an_older_revision_is_replaced() {
        let (server, folder) = (MockServer::start().await, TempFolder::new());
        let (old, new) = (content(1_500), content(2_500));
        serve(&server, "old", Ranges(old.clone())).await;
        serve(&server, "new", Ranges(new.clone())).await;
        let before = folder.store(&[entry("a", "1", vec![file(&server.uri(), "old", &old)])], rules());
        assert_eq!(download(&before, "a").await.state, DownloadState::Installed);
        // Remains of a third revision must not end up in the model.
        fs::create_dir_all(folder.0.join("a.partial")).unwrap();
        fs::write(folder.0.join("a.partial/stray"), "x").unwrap();

        let after = folder.store(&[entry("a", "2", vec![file(&server.uri(), "new", &new)])], rules());
        assert!(!after.is_installed("a"));
        assert_eq!(download(&after, "a").await.state, DownloadState::Installed);
        assert_eq!(installed_bytes(&after, "a", "new"), new);
        assert!(!folder.0.join("a/old").exists() && !folder.0.join("a/stray").exists());
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn deleting_works_unless_a_file_is_in_use() {
        use std::os::windows::fs::OpenOptionsExt;
        let (server, folder, body) = (MockServer::start().await, TempFolder::new(), content(1_500));
        serve(&server, "m", Ranges(body.clone())).await;
        serve(&server, "n", Ranges(body.clone())).await;
        let files = vec![file(&server.uri(), "m", &body), file(&server.uri(), "n", &body)];
        let store = folder.store(&[entry("a", "1", files)], rules());
        store.delete("a").unwrap();
        assert_eq!(download(&store, "a").await.state, DownloadState::Installed);

        // A loaded model does not share its files for deletion.
        let model = File::options().read(true).share_mode(1).open(store.folder("a").unwrap().join("n")).unwrap();
        let error = store.delete("a").unwrap_err();
        assert!(error.message.contains("in use") && error.hint.is_some(), "{error:?}");
        assert!(store.is_installed("a"));
        drop(model);
        store.delete("a").unwrap();
        assert!(!store.is_installed("a"));
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
        assert_eq!(store.delete("b").unwrap_err().code, ErrorCode::NotFound);
    }

    #[test]
    fn a_damaged_installation_does_not_count() {
        let folder = TempFolder::new();
        let body = content(100);
        let model = entry("a", "1", vec![file("http://localhost", "m", &body)]);
        let store = folder.store(&[model], rules());
        fs::create_dir_all(folder.0.join("a")).unwrap();
        fs::write(folder.0.join("a/m"), &body).unwrap();
        assert!(!store.is_installed("a"));
        Manifest::of(&model).write(&folder.0.join("a")).unwrap();
        assert!(store.is_installed("a"));
        fs::write(folder.0.join("a/m"), &body[1..]).unwrap();
        assert!(!store.is_installed("a"));
    }

    #[test]
    fn the_speed_leaves_out_what_was_on_the_disk() {
        let mut meter = SpeedMeter::new(9_000_000);
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(meter.speed(9_000_000), 0);
        let speed = meter.speed(9_001_000);
        assert!((1..=50_000).contains(&speed), "{speed}");
    }

    #[test]
    fn sizes_and_free_space_are_readable() {
        assert_eq!(size_text(1_264_004_139), "1.3 GB");
        assert_eq!(size_text(28_281_165), "28 MB");
        assert!(free_space(&std::env::temp_dir()).unwrap() > 0);
        assert!(free_space(Path::new("Q:\\does not exist")).is_err());
    }
}
