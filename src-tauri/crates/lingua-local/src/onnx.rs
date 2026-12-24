//! Access to ONNX Runtime for the models that sherpa-onnx cannot run.
//!
//! LINGUA ships one `onnxruntime.dll`. sherpa-onnx links against it, and this
//! module loads the same file, so both share one runtime.

use ort::environment::{Environment, ThreadManager};
use ort::session::Session;
use ort::session::builder::SessionBuilder;
use std::fmt::Display;
use std::path::Path;
use std::sync::OnceLock;
use std::thread::JoinHandle;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL};

/// Technical failure of a model. [`crate`] turns it into a sentence for the user.
#[derive(Debug)]
pub struct Failure(pub String);

pub type Result<T> = std::result::Result<T, Failure>;

pub fn failed(reason: impl Display) -> Failure {
    Failure(reason.to_string())
}

impl<T> From<ort::Error<T>> for Failure {
    fn from(error: ort::Error<T>) -> Self {
        Self(error.message().to_owned())
    }
}

/// Settings for the sessions of one model.
#[derive(Debug, Clone)]
pub struct Graph {
    threads: usize,
    parallel: bool,
    entries: Vec<(&'static str, String)>,
    urgent: bool,
}

impl Graph {
    pub fn new(threads: usize) -> Self {
        // Waiting threads must not burn CPU time that the video needs.
        let graph = Self { threads: threads.max(1), parallel: false, entries: vec![], urgent: false };
        graph.with("session.intra_op.allow_spinning", "0")
    }

    /// Adds an entry from `onnxruntime_session_options_config_keys.h`. The last one with a key counts.
    pub fn with(mut self, key: &'static str, value: impl Into<String>) -> Self {
        self.entries.push((key, value.into()));
        self
    }

    /// For a model that makes many short runs one after the other: threads wait awake for the next
    /// piece of work, and sleep as soon as the run is over.
    pub fn eager(self) -> Self {
        self.with("session.intra_op.allow_spinning", "1").with("session.force_spinning_stop", "1")
    }

    /// For a model that has to keep up with the sound: its threads go before those of the other models.
    /// The thread that runs the model needs [`hurry`] as well.
    pub fn urgent(self) -> Self {
        Self { urgent: true, ..self }
    }

    /// For a graph of thousands of small nodes. While it is opened, the runtime compares every value
    /// with all others to find memory that can be used again. That took 3.7 of 5.6 seconds for a voice
    /// with 2700 nodes. The parallel mode does not do it, and the voice is as fast as before.
    pub fn quick_to_open(mut self) -> Self {
        self.parallel = true;
        self.with("session.inter_op.allow_spinning", "0")
    }

    pub fn open(&self, file: &Path) -> Result<Session> {
        Ok(self.builder()?.commit_from_file(file)?)
    }

    /// Opens a graph that also returns `value`, which is computed inside of it.
    pub fn open_with_output(&self, file: &Path, value: &str) -> Result<Session> {
        let mut model = std::fs::read(file).map_err(failed)?;
        // A file may repeat its messages, and the reader joins their lists. So this adds an output to
        // the ones in the file: `graph` is field 7 of a model, `output` 12 of a graph, `name` 1 of a value.
        let field = |number: u8, content: Vec<u8>| [vec![number << 3 | 2, content.len() as u8], content].concat();
        model.extend(field(7, field(12, field(1, value.into()))));
        Ok(self.builder()?.commit_from_memory(&model)?)
    }

    /// For models that are part of the program, or that were changed after reading. ONNX Runtime
    /// makes its own copy.
    pub fn open_bytes(&self, model: &[u8]) -> Result<Session> {
        Ok(self.builder()?.commit_from_memory(model)?)
    }

    fn builder(&self) -> Result<SessionBuilder> {
        let mut builder = Session::builder(environment()?)?.with_intra_threads(self.threads)?;
        // With one thread the runtime would leave the parallel mode again.
        builder = builder.with_parallel_execution(self.parallel)?.with_inter_threads(1 + usize::from(self.parallel))?;
        for (key, value) in &self.entries {
            builder = builder.with_config_entry(key, value)?;
        }
        if self.urgent {
            builder = builder.with_thread_manager(Hurried)?;
        }
        Ok(builder)
    }
}

struct Hurried;

impl ThreadManager for Hurried {
    type Thread = JoinHandle<()>;

    fn create(&self, work: impl FnOnce() + Send + 'static) -> ort::Result<Self::Thread> {
        let run = move || {
            hurry();
            work();
        };
        std::thread::Builder::new().name("lingua-urgent".into()).spawn(run).map_err(ort::Error::wrap)
    }

    fn join(thread: Self::Thread) -> ort::Result<()> {
        thread.join().map_err(|_| ort::Error::new("a thread of a model ended unexpectedly"))
    }
}

/// Lets the present thread go before the others of LINGUA.
pub fn hurry() {
    if let Err(error) = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL) } {
        tracing::warn!(%error, "Windows did not raise the priority of a thread");
    }
}

fn environment() -> Result<&'static Environment> {
    static ENVIRONMENT: OnceLock<std::result::Result<Environment, String>> = OnceLock::new();
    ENVIRONMENT
        .get_or_init(|| {
            // Windows has an older onnxruntime.dll of its own, so the full path matters.
            // The program has it in its own folder. Cargo puts tests up to four folders deeper.
            let library = std::env::current_exe()
                .ok()
                .and_then(|exe| exe.ancestors().skip(1).take(5).map(|d| d.join("onnxruntime.dll")).find(|f| f.exists()))
                .ok_or("onnxruntime.dll is missing next to the program")?;
            ort::init_from(library)
                .map_err(|e| e.to_string())?
                .with_name("lingua")
                .with_telemetry(false)
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(failed)
}

/// Position of the largest value.
pub fn largest(values: &[f32]) -> usize {
    let mut best = (0, f32::MIN);
    for (i, v) in values.iter().enumerate() {
        if *v > best.1 {
            best = (i, *v);
        }
    }
    best.0
}
