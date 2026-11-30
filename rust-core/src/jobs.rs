//! Bounded CPU worker pool. Submit never blocks waiting for queue capacity.
use std::{
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{mpsc, Arc, Mutex},
    thread::{self, JoinHandle},
};

type Task = Box<dyn FnOnce() + Send + 'static>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmitError { Full, Closed }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobError { Panicked, Disconnected }

pub struct Job<T> { receiver: mpsc::Receiver<Result<T, JobError>> }
impl<T> Job<T> {
    /// Returns None while pending. Once a result is consumed, subsequent
    /// polling returns Disconnected.
    pub fn try_take(&self) -> Option<Result<T, JobError>> {
        match self.receiver.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(JobError::Disconnected)),
        }
    }
    pub fn wait(self) -> Result<T, JobError> {
        self.receiver.recv().unwrap_or(Err(JobError::Disconnected))
    }
}

pub struct JobPool {
    sender: Option<mpsc::SyncSender<Task>>,
    workers: Vec<JoinHandle<()>>,
}
impl JobPool {
    /// queue_capacity excludes running jobs. Zero gives rendezvous semantics.
    pub fn new(workers: usize, queue_capacity: usize) -> std::io::Result<Self> {
        if workers == 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "zero workers"));
        }
        let (sender, receiver) = mpsc::sync_channel::<Task>(queue_capacity);
        let receiver = Arc::new(Mutex::new(receiver));
        let mut pool = Self { sender: Some(sender), workers: Vec::new() };
        for index in 0..workers {
            let receiver = Arc::clone(&receiver);
            let worker = thread::Builder::new().name(format!("oe-worker-{index}")).spawn(move || {
                loop {
                    // Release the receive lock before executing, so jobs overlap.
                    let received = match receiver.lock() {
                        Ok(guard) => guard.recv(),
                        Err(_) => return,
                    };
                    match received {
                        Ok(task) => { let _ = catch_unwind(AssertUnwindSafe(task)); }
                        Err(_) => return,
                    }
                }
            })?;
            pool.workers.push(worker);
        }
        Ok(pool)
    }
    pub fn worker_count(&self) -> usize { self.workers.len() }
    pub fn submit<T, F>(&self, f: F) -> Result<Job<T>, SubmitError>
    where T: Send + 'static, F: FnOnce() -> T + Send + 'static {
        let sender = self.sender.as_ref().ok_or(SubmitError::Closed)?;
        let (tx, receiver) = mpsc::sync_channel(1);
        let task: Task = Box::new(move || {
            let result = catch_unwind(AssertUnwindSafe(f)).map_err(|_| JobError::Panicked);
            let _ = tx.send(result);
        });
        sender.try_send(task).map_err(|error| match error {
            mpsc::TrySendError::Full(_) => SubmitError::Full,
            mpsc::TrySendError::Disconnected(_) => SubmitError::Closed,
        })?;
        Ok(Job { receiver })
    }
    /// Close submission and drain accepted jobs. Called from the owning host,
    /// never from a job that depends on another queued job to complete.
    pub fn close(&mut self) {
        self.sender.take();
        let current = thread::current().id();
        // If the pool is dropped by a worker, detach rather than joining peers
        // that might depend on the current job. They drain after disconnection.
        let on_worker = self.workers.iter().any(|w| w.thread().id() == current);
        for worker in self.workers.drain(..) {
            if !on_worker { let _ = worker.join(); }
        }
    }
}
impl Drop for JobPool {
    fn drop(&mut self) { self.close(); }
}
