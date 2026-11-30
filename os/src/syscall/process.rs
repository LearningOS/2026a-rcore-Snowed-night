//! Process management syscalls
use crate::task::{change_program_brk, exit_current_and_run_next, suspend_current_and_run_next};
use crate::task::{current_user_token, current_syscall_count, mmap, munmap};
use crate::mm::{PTEFlags, PageTable, VirtAddr};

#[repr(C)]
#[derive(Debug)]
pub struct TimeVal {
    pub sec: usize,
    pub usec: usize,
}

/// task exits and submit an exit code
pub fn sys_exit(_exit_code: i32) -> ! {
    trace!("kernel: sys_exit");
    exit_current_and_run_next();
    panic!("Unreachable in sys_exit!");
}

/// current task gives up resources for other tasks
pub fn sys_yield() -> isize {
    trace!("kernel: sys_yield");
    suspend_current_and_run_next();
    0
}

/// Write seconds and microseconds to user memory.
pub fn sys_get_time(ts: *mut TimeVal, _tz: usize) -> isize {
    let micros = crate::timer::get_time_us();
    let mut bytes = [0; core::mem::size_of::<TimeVal>()];
    let word = core::mem::size_of::<usize>();
    bytes[..word].copy_from_slice(&(micros / 1_000_000).to_ne_bytes());
    bytes[word..].copy_from_slice(&(micros % 1_000_000).to_ne_bytes());

    if crate::mm::copy_to_user(current_user_token(), ts as usize, &bytes) {
        0
    } else {
        -1
    }
}

/// 通过当前任务页表读写一个字节，或查询调用次数。
pub fn sys_trace(trace_request: usize, id: usize, data: usize) -> isize {
    let permission = match trace_request {
        0 => PTEFlags::R,
        1 => PTEFlags::W,
        2 => return current_syscall_count(id) as isize,
        _ => return -1,
    };
    let va = VirtAddr::from(id);
    if usize::from(va) != id {
        return -1;
    }
    let table = PageTable::from_token(current_user_token());
    let Some(pte) = table.translate(va.floor()) else {
        return -1;
    };
    if !pte.flags().contains(PTEFlags::V | PTEFlags::U | permission) {
        return -1;
    }
    let byte = &mut pte.ppn().get_bytes_array()[va.page_offset()];
    if trace_request == 0 {
        *byte as isize
    } else {
        *byte = data as u8;
        0
    }
}

/// 创建匿名映射。
pub fn sys_mmap(start: usize, len: usize, prot: usize) -> isize {
    if mmap(start, len, prot) { 0 } else { -1 }
}

/// 解除匿名映射。
pub fn sys_munmap(start: usize, len: usize) -> isize {
    if munmap(start, len) { 0 } else { -1 }
}
/// change data segment size
pub fn sys_sbrk(size: i32) -> isize {
    trace!("kernel: sys_sbrk");
    if let Some(old_brk) = change_program_brk(size) {
        old_brk as isize
    } else {
        -1
    }
}
