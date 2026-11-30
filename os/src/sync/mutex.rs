//! Mutex (spin-like and blocking(sleep))

use super::UPSafeCell;
use crate::task::TaskControlBlock;
use crate::task::{block_current_and_run_next, suspend_current_and_run_next};
use crate::task::{current_task, wakeup_task};
use alloc::{collections::VecDeque, sync::Arc};

/// Mutex trait
pub trait Mutex: Sync + Send {
    /// 读取当前所有者，供等待环检查使用。
    fn owner(&self) -> Option<usize>;
    /// Lock the mutex
    fn lock(&self);
    /// Unlock the mutex
    fn unlock(&self);
}

/// Spinlock Mutex struct
pub struct MutexSpin {
    owner: UPSafeCell<Option<usize>>,
}

impl MutexSpin {
    /// Create a new spinlock mutex
    pub fn new() -> Self {
        Self {
            owner: unsafe { UPSafeCell::new(None) },
        }
    }
}

impl Mutex for MutexSpin {
    fn owner(&self) -> Option<usize> {
        *self.owner.exclusive_access()
    }

    /// Lock the spinlock mutex
    fn lock(&self) {
        trace!("kernel: MutexSpin::lock");
        loop {
            let mut owner = self.owner.exclusive_access();
            if owner.is_some() {
                drop(owner);
                suspend_current_and_run_next();
                continue;
            } else {
                *owner = Some(super::thread_id(&current_task().unwrap()));
                return;
            }
        }
    }

    fn unlock(&self) {
        trace!("kernel: MutexSpin::unlock");
        *self.owner.exclusive_access() = None;
    }
}

/// Blocking Mutex struct
pub struct MutexBlocking {
    inner: UPSafeCell<MutexBlockingInner>,
}

pub struct MutexBlockingInner {
    owner: Option<usize>,
    wait_queue: VecDeque<Arc<TaskControlBlock>>,
}

impl MutexBlocking {
    /// Create a new blocking mutex
    pub fn new() -> Self {
        trace!("kernel: MutexBlocking::new");
        Self {
            inner: unsafe {
                UPSafeCell::new(MutexBlockingInner {
                    owner: None,
                    wait_queue: VecDeque::new(),
                })
            },
        }
    }
}

impl Mutex for MutexBlocking {
    fn owner(&self) -> Option<usize> {
        self.inner.exclusive_access().owner
    }

    /// lock the blocking mutex
    fn lock(&self) {
        trace!("kernel: MutexBlocking::lock");
        let mut mutex_inner = self.inner.exclusive_access();
        if mutex_inner.owner.is_some() {
            mutex_inner.wait_queue.push_back(current_task().unwrap());
            drop(mutex_inner);
            block_current_and_run_next();
        } else {
            mutex_inner.owner = Some(super::thread_id(&current_task().unwrap()));
        }
    }

    /// unlock the blocking mutex
    fn unlock(&self) {
        trace!("kernel: MutexBlocking::unlock");
        let mut mutex_inner = self.inner.exclusive_access();
        assert!(mutex_inner.owner.is_some());
        if let Some(waking_task) = mutex_inner.wait_queue.pop_front() {
            // 唤醒之前先交接所有权，避免其他线程插队。
            mutex_inner.owner = Some(super::thread_id(&waking_task));
            wakeup_task(waking_task);
        } else {
            mutex_inner.owner = None;
        }
    }
}
