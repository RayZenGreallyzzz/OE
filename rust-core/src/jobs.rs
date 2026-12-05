//! Bounded CPU worker pool. Submit never blocks waiting for queue capacity.
use std::{
    collections::VecDeque,
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{atomic::{AtomicBool, Ordering}, mpsc, Arc, Condvar, Mutex},
    thread::{self, JoinHandle},
    time::Instant,
};

type Task = Box<dyn FnOnce() + Send + 'static>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmitError { Full, Closed, PriorityUnsupported }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobError { Panicked, Disconnected, Cancelled, DeadlineExceeded }

/// Cloneable cooperative cancellation signal for a single task.
/// Dropping a token does not cancel the task.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);
impl CancelToken {
    pub fn new() -> Self { Self::default() }
    pub fn cancel(&self) { self.0.store(true, Ordering::Release); }
    pub fn is_cancelled(&self) -> bool { self.0.load(Ordering::Acquire) }
}

/// Wall-clock deadline includes time waiting in the queue.
/// Cancellation takes precedence when both conditions hold.
#[derive(Debug, Clone)]
pub struct JobContext {
    token: CancelToken,
    deadline: Option<Instant>,
}
impl JobContext {
    pub fn new(token: CancelToken, deadline: Option<Instant>) -> Self {
        Self { token, deadline }
    }
    pub fn token(&self) -> &CancelToken { &self.token }
    pub fn deadline(&self) -> Option<Instant> { self.deadline }
    pub fn checkpoint(&self) -> Result<(), JobError> {
        if self.token.is_cancelled() {
            return Err(JobError::Cancelled);
        }
        if self.deadline.is_some_and(|d| Instant::now() >= d) {
            return Err(JobError::DeadlineExceeded);
        }
        Ok(())
    }
}

/// Handle for a controlled task. Cancellation is a request, not a join.
/// It cannot interrupt blocking operations or undo side effects.
pub struct ControlledJob<T> {
    job: Job<T>,
    token: CancelToken,
}
impl<T> ControlledJob<T> {
    pub fn cancel(&self) { self.token.cancel(); }
    pub fn token(&self) -> CancelToken { self.token.clone() }
    pub fn try_take(&self) -> Option<Result<T, JobError>> { self.job.try_take() }
    pub fn wait(self) -> Result<T, JobError> { self.job.wait() }
}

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

/// Dispatch priority, not an operating-system thread priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Priority { Interactive, Normal, Background }
impl Priority {
    fn index(self) -> usize {
        match self { Self::Interactive => 0, Self::Normal => 1, Self::Background => 2 }
    }
}

// Weighted round robin. FIFO within each class; work-conserving when a
// class is empty. Bound applies to waiting jobs, not running jobs.
const DISPATCH: [usize; 7] = [0, 0, 0, 0, 1, 1, 2];
struct PriorityState {
    queues: [VecDeque<Task>; 3],
    capacity: usize,
    len: usize,
    cursor: usize,
    closed: bool,
}
impl PriorityState {
    fn new(capacity: usize) -> Self {
        Self { queues: std::array::from_fn(|_| VecDeque::new()), capacity, len: 0, cursor: 0, closed: false }
    }
    fn push(&mut self, priority: Priority, task: Task) -> Result<(), (SubmitError, Task)> {
        if self.closed { return Err((SubmitError::Closed, task)); }
        if self.len >= self.capacity { return Err((SubmitError::Full, task)); }
        self.queues[priority.index()].push_back(task);
        self.len += 1;
        Ok(())
    }
    fn pop(&mut self) -> Option<Task> {
        for offset in 0..DISPATCH.len() {
            let slot = (self.cursor + offset) % DISPATCH.len();
            if let Some(task) = self.queues[DISPATCH[slot]].pop_front() {
                self.cursor = (slot + 1) % DISPATCH.len();
                self.len -= 1;
                return Some(task);
            }
        }
        None
    }
}
struct PriorityShared { state: Mutex<PriorityState>, ready: Condvar }
impl PriorityShared {
    fn new(capacity: usize) -> Self {
        Self { state: Mutex::new(PriorityState::new(capacity)), ready: Condvar::new() }
    }
    fn submit(&self, priority: Priority, task: Task) -> Result<(), SubmitError> {
        // Drop rejected task outside the lock: captured values may have custom Drop.
        let result = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            state.push(priority, task)
        };
        match result {
            Ok(()) => { self.ready.notify_one(); Ok(()) }
            Err((error, task)) => { drop(task); Err(error) }
        }
    }
    fn receive(&self) -> Option<Task> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(task) = state.pop() { return Some(task); }
            if state.closed { return None; }
            state = self.ready.wait(state).unwrap_or_else(|e| e.into_inner());
        }
    }
    fn close(&self) {
        {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            state.closed = true;
        }
        self.ready.notify_all();
    }
}

enum Sender { Fifo(mpsc::SyncSender<Task>), Prioritized(Arc<PriorityShared>) }

pub struct JobPool {
    sender: Option<Sender>,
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
        let mut pool = Self { sender: Some(Sender::Fifo(sender)), workers: Vec::new() };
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
    /// Opt-in weighted-priority queue. Requires nonzero queue capacity.
    /// Existing FIFO constructor retains rendezvous support at capacity zero.
    pub fn new_prioritized(workers: usize, queue_capacity: usize) -> std::io::Result<Self> {
        if workers == 0 || queue_capacity == 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput,
                "priority pool requires workers and queue capacity"));
        }
        let shared = Arc::new(PriorityShared::new(queue_capacity));
        let mut pool = Self { sender: Some(Sender::Prioritized(shared.clone())), workers: Vec::new() };
        for index in 0..workers {
            let shared = shared.clone();
            let worker = thread::Builder::new().name(format!("oe-priority-{index}")).spawn(move || {
                while let Some(task) = shared.receive() {
                    let _ = catch_unwind(AssertUnwindSafe(task));
                }
            })?;
            pool.workers.push(worker);
        }
        Ok(pool)
    }
    /// Snapshot of waiting jobs (not running jobs) and maximum queue size.
    /// Available only for open prioritized pools.
    pub fn queue_snapshot(&self) -> Option<(usize, usize)> {
        let Sender::Prioritized(shared) = self.sender.as_ref()? else { return None; };
        let state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
        Some((state.len, state.capacity))
    }
    pub fn worker_count(&self) -> usize { self.workers.len() }
    pub fn submit<T, F>(&self, f: F) -> Result<Job<T>, SubmitError>
    where T: Send + 'static, F: FnOnce() -> T + Send + 'static {
        self.submit_result(Priority::Normal, move || Ok(f()))
    }
    /// Submit cooperative work with an optional absolute deadline.
    /// Check before running and before publishing a successful result;
    /// long-running closures should also call ctx.checkpoint() between chunks.
    /// A result already published is not changed by a later cancellation.
    /// Cancelled queued tasks retain their queue slot until dequeued.
    pub fn submit_controlled<T, F>(&self, deadline: Option<Instant>, f: F) -> Result<ControlledJob<T>, SubmitError>
    where T: Send + 'static, F: FnOnce(&JobContext) -> Result<T, JobError> + Send + 'static {
        self.submit_controlled_priority(Priority::Normal, deadline, f)
    }
    /// Non-normal priorities require new_prioritized. A running job is never
    /// preempted. The dispatch ratio under sustained backlog is 4:2:1.
    pub fn submit_controlled_priority<T, F>(&self, priority: Priority, deadline: Option<Instant>, f: F)
        -> Result<ControlledJob<T>, SubmitError>
    where T: Send + 'static, F: FnOnce(&JobContext) -> Result<T, JobError> + Send + 'static {
        let token = CancelToken::new();
        let ctx = JobContext::new(token.clone(), deadline);
        let job = self.submit_result(priority, move || {
            ctx.checkpoint()?;
            let value = f(&ctx)?;
            ctx.checkpoint()?;
            Ok(value)
        })?;
        Ok(ControlledJob { job, token })
    }
    fn submit_result<T, F>(&self, priority: Priority, f: F) -> Result<Job<T>, SubmitError>
    where T: Send + 'static, F: FnOnce() -> Result<T, JobError> + Send + 'static {
        let sender = self.sender.as_ref().ok_or(SubmitError::Closed)?;
        let (tx, receiver) = mpsc::sync_channel(1);
        let task: Task = Box::new(move || {
            let result = catch_unwind(AssertUnwindSafe(f)).unwrap_or(Err(JobError::Panicked));
            let _ = tx.send(result);
        });
        match sender {
            Sender::Fifo(sender) => {
                if priority != Priority::Normal { return Err(SubmitError::PriorityUnsupported); }
                sender.try_send(task).map_err(|error| match error {
                    mpsc::TrySendError::Full(_) => SubmitError::Full,
                    mpsc::TrySendError::Disconnected(_) => SubmitError::Closed,
                })?;
            }
            Sender::Prioritized(shared) => shared.submit(priority, task)?,
        }
        Ok(Job { receiver })
    }
    /// Close submission and drain accepted jobs. Called from the owning host,
    /// never from a job that depends on another queued job to complete.
    pub fn close(&mut self) {
        if let Some(Sender::Prioritized(shared)) = self.sender.take() { shared.close(); }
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

#[cfg(test)]
mod controlled_tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn successful_work_and_expired_deadline() {
        let pool = JobPool::new(1, 2).unwrap();
        let job = pool.submit_controlled(None, |ctx| {
            ctx.checkpoint()?;
            Ok(42)
        }).unwrap();
        assert_eq!(job.wait(), Ok(42));
        let expired = pool.submit_controlled(Some(Instant::now()), |_| -> Result<(), JobError> {
            panic!("expired job must not execute");
        }).unwrap();
        assert_eq!(expired.wait(), Err(JobError::DeadlineExceeded));
    }

    #[test]
    fn cancel_queued_task_preserves_bounded_queue() {
        let pool = JobPool::new(1, 1).unwrap();
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let first = pool.submit(move || {
            started_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        }).unwrap();
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let job = pool.submit_controlled(None, |_| -> Result<(), JobError> {
            panic!("cancelled job must not execute");
        }).unwrap();
        job.cancel();
        assert!(matches!(pool.submit(|| ()), Err(SubmitError::Full)));
        release_tx.send(()).unwrap();
        assert_eq!(first.wait(), Ok(()));
        assert_eq!(job.wait(), Err(JobError::Cancelled));
        assert_eq!(pool.submit(|| 9).unwrap().wait(), Ok(9));
    }

    #[test]
    fn cancel_running_task_at_checkpoint() {
        let pool = JobPool::new(1, 1).unwrap();
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let job = pool.submit_controlled(None, move |ctx| {
            started_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            ctx.checkpoint()?;
            Ok(7)
        }).unwrap();
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        job.token().cancel();
        release_tx.send(()).unwrap();
        assert_eq!(job.wait(), Err(JobError::Cancelled));
    }

    #[test]
    fn successful_value_is_discarded_if_cancelled_before_final_check() {
        let pool = JobPool::new(1, 1).unwrap();
        let job = pool.submit_controlled(None, |ctx| {
            ctx.token().cancel();
            Ok(5)
        }).unwrap();
        assert_eq!(job.wait(), Err(JobError::Cancelled));
    }

    #[test]
    fn panic_and_close_keep_legacy_behavior() {
        let mut pool = JobPool::new(1, 1).unwrap();
        let job = pool.submit_controlled(None, |_| -> Result<(), JobError> {
            panic!("intentional");
        }).unwrap();
        assert_eq!(job.wait(), Err(JobError::Panicked));
        assert_eq!(pool.submit(|| 3).unwrap().wait(), Ok(3));
        pool.close();
        assert!(matches!(pool.submit_controlled(None, |_| Ok(())), Err(SubmitError::Closed)));
    }

    #[test]
    fn token_is_idempotent_and_cancellation_has_precedence() {
        let token = CancelToken::new();
        let ctx = JobContext::new(token.clone(), Some(Instant::now()));
        assert_eq!(ctx.checkpoint(), Err(JobError::DeadlineExceeded));
        token.cancel();
        token.cancel();
        assert_eq!(ctx.checkpoint(), Err(JobError::Cancelled));
    }
}

#[cfg(test)]
mod priority_tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn weighted_dispatch_preserves_fifo_and_background_progress() {
        let mut queue = PriorityState::new(14);
        let (tx, rx) = mpsc::channel();
        for (priority, base, count) in [
            (Priority::Interactive, 0, 8), (Priority::Normal, 100, 4), (Priority::Background, 200, 2)
        ] {
            for i in 0..count {
                let tx = tx.clone();
                assert!(queue.push(priority, Box::new(move || { tx.send(base + i).unwrap(); })).is_ok());
            }
        }
        assert!(matches!(queue.push(Priority::Interactive, Box::new(|| {})), Err((SubmitError::Full, _))));
        while let Some(task) = queue.pop() { task(); }
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), vec![0,1,2,3,100,101,200,4,5,6,7,102,103,201]);
        assert_eq!(queue.len, 0);
    }

    #[test]
    fn priority_worker_drains_and_keeps_legacy_submission() {
        let mut pool = JobPool::new_prioritized(1, 4).unwrap();
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let blocker = pool.submit_controlled_priority(Priority::Background, None, move |_| {
            started_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            Ok(())
        }).unwrap();
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let (tx, rx) = mpsc::channel();
        let tx_low = tx.clone();
        let low = pool.submit_controlled_priority(Priority::Background, None, move |_| {
            tx_low.send(3).unwrap(); Ok(())
        }).unwrap();
        let tx_high = tx.clone();
        let high = pool.submit_controlled_priority(Priority::Interactive, None, move |_| {
            tx_high.send(1).unwrap(); Ok(())
        }).unwrap();
        let normal = pool.submit(move || tx.send(2).unwrap()).unwrap();
        release_tx.send(()).unwrap();
        blocker.wait().unwrap();
        pool.close();
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), vec![1,2,3]);
        assert_eq!(high.wait(), Ok(()));
        assert_eq!(normal.wait(), Ok(()));
        assert_eq!(low.wait(), Ok(()));
        assert!(matches!(pool.submit(|| ()), Err(SubmitError::Closed)));
    }

    #[test]
    fn fifo_rejects_priority_and_priority_pool_rejects_zero_capacity() {
        let pool = JobPool::new(1, 1).unwrap();
        assert!(matches!(pool.submit_controlled_priority(Priority::Interactive, None, |_| Ok(())),
            Err(SubmitError::PriorityUnsupported)));
        assert!(JobPool::new_prioritized(1, 0).is_err());
    }
}
