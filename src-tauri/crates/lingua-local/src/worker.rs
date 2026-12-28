//! Keeps one model in memory and gives it one job at a time.

use lingua_types::{AppError, AppResult};
use std::sync::Arc;
use tokio::sync::Mutex;

type Load<M> = dyn Fn() -> AppResult<M> + Send + Sync;

/// Loads the model for the first job and frees its memory in [`Worker::release`].
/// Jobs run in the order of the calls, away from the async tasks.
pub struct Worker<M> {
    load: Arc<Load<M>>,
    slot: Arc<Mutex<Option<M>>>,
}

impl<M: Send + 'static> Worker<M> {
    /// Nothing is loaded before the first job.
    pub fn new(load: impl Fn() -> AppResult<M> + Send + Sync + 'static) -> Self {
        Self { load: Arc::new(load), slot: Arc::default() }
    }

    /// Loads the model and gives it a `first` job, because that one always takes longer than the next ones.
    /// A model that is in memory already has nothing to do.
    pub async fn prepare(&self, first: impl FnOnce(&mut M) -> AppResult<()> + Send + 'static) -> AppResult<()> {
        let load = self.load.clone();
        self.with_slot(move |slot| {
            if slot.is_none() {
                let mut model = load()?;
                first(&mut model)?;
                *slot = Some(model);
            }
            Ok(())
        })
        .await
    }

    /// Runs `job` as soon as the model is free. Dropping the future before that means that the
    /// job never starts. A job that runs already keeps the model until it returns.
    pub async fn run<T: Send + 'static>(
        &self,
        job: impl FnOnce(&mut M) -> AppResult<T> + Send + 'static,
    ) -> AppResult<T> {
        let load = self.load.clone();
        self.with_slot(move |slot| {
            // A model that panics is not put back, so the next job loads a new one.
            let mut model = slot.take().map_or_else(|| load(), Ok)?;
            let result = job(&mut model);
            *slot = Some(model);
            result
        })
        .await
    }

    /// Waits for the jobs that came before, because the memory is in use until then.
    pub async fn release(&self) {
        // Freeing a large model takes a moment, so it must not happen on an async task either.
        let _ = self
            .with_slot(|slot| {
                *slot = None;
                Ok(())
            })
            .await;
    }

    async fn with_slot<T: Send + 'static>(
        &self,
        job: impl FnOnce(&mut Option<M>) -> AppResult<T> + Send + 'static,
    ) -> AppResult<T> {
        let mut slot = self.slot.clone().lock_owned().await;
        tokio::task::spawn_blocking(move || job(&mut slot)).await.map_err(|error| {
            tracing::error!(%error, "a local model ended unexpectedly");
            AppError::internal("A model on this computer stopped unexpectedly.")
                .with_hint("Start the translation again.")
        })?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingua_types::ErrorCode;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

    struct Model(Arc<AtomicUsize>);

    impl Drop for Model {
        fn drop(&mut self) {
            self.0.fetch_add(1, SeqCst);
        }
    }

    /// A worker, the number of loads and the number of freed models.
    fn worker(failures: usize) -> (Worker<Model>, Arc<AtomicUsize>, Arc<AtomicUsize>) {
        let (loads, freed) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let counters = (loads.clone(), freed.clone());
        let load = move || {
            if counters.0.fetch_add(1, SeqCst) < failures {
                return Err(AppError::new(ErrorCode::ModelLoadFailed, "No memory."));
            }
            Ok(Model(counters.1.clone()))
        };
        (Worker::new(load), loads, freed)
    }

    #[tokio::test]
    async fn a_model_is_loaded_once_and_freed_on_request() {
        let (worker, loads, freed) = worker(0);
        worker.release().await;
        assert_eq!(loads.load(SeqCst), 0);
        for i in 0..3 {
            assert_eq!(worker.run(move |_| Ok(i)).await, Ok(i));
        }
        assert_eq!((loads.load(SeqCst), freed.load(SeqCst)), (1, 0));
        worker.release().await;
        assert_eq!(freed.load(SeqCst), 1);
        worker.run(|_| Ok(())).await.unwrap();
        assert_eq!(loads.load(SeqCst), 2);
    }

    #[tokio::test]
    async fn only_a_model_that_was_just_loaded_gets_a_first_job() {
        let (worker, loads, _) = worker(0);
        let first_jobs = Arc::new(AtomicUsize::new(0));
        let prepare = || {
            let count = first_jobs.clone();
            worker.prepare(move |_| {
                count.fetch_add(1, SeqCst);
                Ok(())
            })
        };
        prepare().await.unwrap();
        prepare().await.unwrap();
        assert_eq!((loads.load(SeqCst), first_jobs.load(SeqCst)), (1, 1));
        worker.release().await;
        prepare().await.unwrap();
        assert_eq!((loads.load(SeqCst), first_jobs.load(SeqCst)), (2, 2));
    }

    #[tokio::test]
    async fn a_failed_load_is_reported_and_tried_again() {
        let (worker, _, _) = worker(1);
        assert_eq!(worker.run(|_| Ok(())).await.unwrap_err().code, ErrorCode::ModelLoadFailed);
        assert_eq!(worker.run(|_| Ok(1)).await, Ok(1));
    }

    #[tokio::test]
    async fn a_model_that_panics_is_replaced() {
        let (worker, loads, freed) = worker(0);
        let error = worker.run(|_| -> AppResult<()> { panic!("broken") }).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::Internal);
        assert_eq!(freed.load(SeqCst), 1);
        assert_eq!(worker.run(|_| Ok(1)).await, Ok(1));
        assert_eq!(loads.load(SeqCst), 2);
    }

    #[tokio::test]
    async fn a_job_nobody_waits_for_never_starts() {
        let (worker, _, _) = worker(0);
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let first = worker.run(move |_| Ok(wait.recv().is_ok()));
        let mut first = std::pin::pin!(first);
        assert!(futures_poll(&mut first).await.is_none());
        {
            let second = worker.run(|_| -> AppResult<()> { panic!("must not run") });
            let mut second = std::pin::pin!(second);
            assert!(futures_poll(&mut second).await.is_none());
        }
        go.send(()).unwrap();
        assert_eq!(first.await, Ok(true));
        assert_eq!(worker.run(|_| Ok(1)).await, Ok(1));
    }

    /// Starts a future without waiting for it.
    async fn futures_poll<F: Future>(future: &mut std::pin::Pin<&mut F>) -> Option<F::Output> {
        std::future::poll_fn(|context| {
            std::task::Poll::Ready(match future.as_mut().poll(context) {
                std::task::Poll::Ready(value) => Some(value),
                std::task::Poll::Pending => None,
            })
        })
        .await
    }
}
