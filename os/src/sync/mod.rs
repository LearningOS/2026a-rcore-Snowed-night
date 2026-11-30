//! Synchronization and interior mutability primitives

mod condvar;
mod mutex;
mod semaphore;
mod up;

pub use condvar::Condvar;
pub use mutex::{Mutex, MutexBlocking, MutexSpin};
pub use semaphore::Semaphore;
pub use up::UPSafeCell;

pub(crate) fn thread_id(task: &crate::task::TaskControlBlock) -> usize {
    task.inner_exclusive_access().res.as_ref().unwrap().tid
}
