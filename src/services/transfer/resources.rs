//! Shared transfer resource limits, adaptive worker control, and reusable bounded buffers.
use std::{
    ops::{Deref, DerefMut},
    sync::{
        Arc, Condvar, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

const BUFFER_CLASSES: [usize; 6] = [
    64 * 1024,
    128 * 1024,
    256 * 1024,
    512 * 1024,
    1024 * 1024,
    2 * 1024 * 1024,
];
const DESKTOP_BUDGET: usize = 64 * 1024 * 1024;
const MOBILE_BUDGET: usize = 24 * 1024 * 1024;
const IDLE_TIMEOUT: Duration = Duration::from_millis(50);
const ADAPT_MIN_INTERVAL: Duration = Duration::from_secs(1);
static ADAPTIVE_BUFFER_BYTES: AtomicUsize = AtomicUsize::new(256 * 1024);

#[derive(Default)]
struct PoolState {
    free: Vec<Vec<u8>>,
    allocated: usize,
    active: usize,
}

struct PoolInner {
    max_bytes: usize,
    retained_bytes: usize,
    state: Mutex<PoolState>,
    available: Condvar,
}

#[derive(Clone)]
pub(crate) struct BufferPool(Arc<PoolInner>);

pub(crate) struct BufferLease {
    pool: Arc<PoolInner>,
    buffer: Option<Vec<u8>>,
}

impl BufferPool {
    fn new(max_bytes: usize, retained_bytes: usize) -> Self {
        Self(Arc::new(PoolInner {
            max_bytes,
            retained_bytes,
            state: Mutex::new(PoolState::default()),
            available: Condvar::new(),
        }))
    }

    pub(crate) fn acquire(&self, preferred: usize, stop: &AtomicBool) -> Option<BufferLease> {
        let capacity = buffer_class(preferred);
        let mut state = self.0.state.lock().ok()?;
        loop {
            if stop.load(Ordering::Acquire) {
                return None;
            }
            if let Some(index) = state
                .free
                .iter()
                .enumerate()
                .filter(|(_, buffer)| buffer.capacity() >= capacity)
                .min_by_key(|(_, buffer)| buffer.capacity())
                .map(|(index, _)| index)
            {
                let buffer = state.free.swap_remove(index);
                state.active = state.active.saturating_add(buffer.capacity());
                return Some(BufferLease {
                    pool: self.0.clone(),
                    buffer: Some(buffer),
                });
            }
            if state.allocated.saturating_add(capacity) <= self.0.max_bytes {
                let mut buffer = Vec::new();
                if buffer.try_reserve_exact(capacity).is_err() {
                    return None;
                }
                buffer.resize(capacity, 0);
                state.allocated += capacity;
                state.active += capacity;
                return Some(BufferLease {
                    pool: self.0.clone(),
                    buffer: Some(buffer),
                });
            }
            let (next, _) = self.0.available.wait_timeout(state, IDLE_TIMEOUT).ok()?;
            state = next;
        }
    }

    #[cfg(test)]
    fn metrics(&self) -> (usize, usize, usize) {
        self.0
            .state
            .lock()
            .map(|state| (state.allocated, state.active, state.free.len()))
            .unwrap_or_default()
    }
}

impl Deref for BufferLease {
    type Target = [u8];

    fn deref(&self) -> &Self::Target {
        self.buffer.as_deref().unwrap_or_default()
    }
}

impl DerefMut for BufferLease {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.buffer.as_deref_mut().unwrap_or_default()
    }
}

impl Drop for BufferLease {
    fn drop(&mut self) {
        let Some(buffer) = self.buffer.take() else {
            return;
        };
        if let Ok(mut state) = self.pool.state.lock() {
            let capacity = buffer.capacity();
            state.active = state.active.saturating_sub(capacity);
            if state.allocated.saturating_sub(state.active) <= self.pool.retained_bytes {
                state.free.push(buffer);
            } else {
                state.allocated = state.allocated.saturating_sub(capacity);
            }
            self.pool.available.notify_one();
        }
    }
}

pub(crate) fn global_buffer_pool() -> BufferPool {
    static POOL: OnceLock<BufferPool> = OnceLock::new();
    POOL.get_or_init(|| {
        let budget = if cfg!(any(target_os = "android", target_os = "ios")) {
            MOBILE_BUDGET
        } else {
            DESKTOP_BUDGET
        };
        BufferPool::new(budget, budget / 2)
    })
    .clone()
}

pub(crate) fn buffer_class(preferred: usize) -> usize {
    BUFFER_CLASSES
        .into_iter()
        .find(|size| *size >= preferred)
        .unwrap_or(*BUFFER_CLASSES.last().unwrap_or(&BUFFER_CLASSES[0]))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Limits {
    active: usize,
    target: usize,
    maximum: usize,
    previous_throughput: Option<u64>,
    improving_windows: u8,
    last_adjustment: Instant,
}

pub(crate) struct AdaptiveConcurrency {
    limits: Mutex<Limits>,
    changed: Condvar,
}

impl AdaptiveConcurrency {
    fn new(maximum: usize) -> Self {
        Self {
            limits: Mutex::new(Limits {
                active: 0,
                target: 4.min(maximum).max(1),
                maximum: maximum.max(1),
                previous_throughput: None,
                improving_windows: 0,
                last_adjustment: Instant::now(),
            }),
            changed: Condvar::new(),
        }
    }

    pub(crate) fn acquire(&self, stop: &AtomicBool) -> Option<WorkerPermit<'_>> {
        let mut limits = self.limits.lock().ok()?;
        loop {
            if stop.load(Ordering::Acquire) {
                return None;
            }
            if limits.active < limits.target {
                limits.active += 1;
                return Some(WorkerPermit { controller: self });
            }
            let (next, _) = self.changed.wait_timeout(limits, IDLE_TIMEOUT).ok()?;
            limits = next;
        }
    }

    pub(crate) fn observe(&self, bytes: u64, elapsed: Duration, succeeded: bool) {
        let Ok(mut limits) = self.limits.lock() else {
            return;
        };
        if !succeeded {
            limits.target = (limits.target / 2).max(1);
            limits.improving_windows = 0;
            limits.last_adjustment = Instant::now();
            self.changed.notify_all();
            return;
        }
        if bytes < 2 * 1024 * 1024 || elapsed < Duration::from_millis(250) {
            return;
        }
        let throughput = ((u128::from(bytes) * 1_000_000_000) / elapsed.as_nanos().max(1))
            .min(u128::from(u64::MAX)) as u64;
        if let Some(previous) = limits.previous_throughput {
            if throughput > previous.saturating_mul(108) / 100 {
                limits.improving_windows = limits.improving_windows.saturating_add(1);
            } else if throughput < previous.saturating_mul(80) / 100 {
                limits.target = (limits.target * 3 / 4).max(1);
                limits.improving_windows = 0;
                limits.last_adjustment = Instant::now();
            } else {
                limits.improving_windows = 0;
            }
            if limits.improving_windows >= 2
                && limits.target < limits.maximum
                && limits.last_adjustment.elapsed() >= ADAPT_MIN_INTERVAL
            {
                limits.target += 1;
                limits.improving_windows = 0;
                limits.last_adjustment = Instant::now();
            }
        }
        limits.previous_throughput = Some(throughput);
        self.changed.notify_all();
    }

    pub(crate) fn current_target(&self) -> usize {
        self.limits.lock().map(|limits| limits.target).unwrap_or(1)
    }
}

pub(crate) fn max_workers() -> usize {
    if cfg!(any(target_os = "android", target_os = "ios")) {
        8
    } else {
        16
    }
}

pub(crate) fn adaptive_buffer_size(file_bytes: u64, workers: usize) -> usize {
    let measured = ADAPTIVE_BUFFER_BYTES.load(Ordering::Relaxed);
    let concurrent_limit = if workers >= 8 {
        512 * 1024
    } else if workers >= 4 {
        1024 * 1024
    } else {
        2 * 1024 * 1024
    };
    let desired = measured.min(concurrent_limit).max(64 * 1024);
    desired.min(
        usize::try_from(file_bytes)
            .unwrap_or(usize::MAX)
            .max(64 * 1024),
    )
}

pub(crate) fn observe_buffer_throughput(bytes: u64, elapsed: Duration) {
    if bytes < 2 * 1024 * 1024 || elapsed < Duration::from_millis(250) {
        return;
    }
    let throughput = u128::from(bytes) * 1_000_000_000 / elapsed.as_nanos().max(1);
    let next = if throughput > 32 * 1024 * 1024 {
        1024 * 1024
    } else if throughput < 2 * 1024 * 1024 {
        128 * 1024
    } else {
        256 * 1024
    };
    ADAPTIVE_BUFFER_BYTES.store(next, Ordering::Relaxed);
}

pub(crate) fn global_concurrency() -> &'static AdaptiveConcurrency {
    static CONTROLLER: OnceLock<AdaptiveConcurrency> = OnceLock::new();
    CONTROLLER.get_or_init(|| AdaptiveConcurrency::new(max_workers()))
}

pub(crate) struct WorkerPermit<'a> {
    controller: &'a AdaptiveConcurrency,
}

impl Drop for WorkerPermit<'_> {
    fn drop(&mut self) {
        if let Ok(mut limits) = self.controller.limits.lock() {
            limits.active = limits.active.saturating_sub(1);
            self.controller.changed.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AdaptiveConcurrency, BufferPool, buffer_class};
    use std::{
        sync::atomic::AtomicBool,
        time::{Duration, Instant},
    };

    #[test]
    fn buffer_classes_and_pool_remain_bounded_and_reuse_storage() {
        assert_eq!(buffer_class(65 * 1024), 128 * 1024);
        assert_eq!(buffer_class(usize::MAX), 2 * 1024 * 1024);
        let pool = BufferPool::new(256 * 1024, 128 * 1024);
        let stop = AtomicBool::new(false);
        let first = pool.acquire(64 * 1024, &stop).unwrap();
        assert_eq!(first.len(), 64 * 1024);
        drop(first);
        let metrics = pool.metrics();
        assert_eq!(metrics, (64 * 1024, 0, 1));
        let reused = pool.acquire(64 * 1024, &stop).unwrap();
        assert_eq!(pool.metrics().0, 64 * 1024);
        drop(reused);
    }

    #[test]
    fn adaptive_limit_uses_failure_decrease_and_bounded_growth() {
        let controller = AdaptiveConcurrency::new(3);
        assert_eq!(controller.current_target(), 3);
        controller.observe(0, Duration::ZERO, false);
        assert_eq!(controller.current_target(), 1);
        let start = Instant::now();
        for _ in 0..10 {
            controller.observe(8 * 1024 * 1024, Duration::from_secs(1), true);
        }
        assert!((1..=3).contains(&controller.current_target()));
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
