//! File and filesystem-related syscalls
use crate::fs::{open_file, OpenFlags, Stat, ROOT_INODE};
use crate::mm::{copy_to_user, read_user_cstr, translated_byte_buffer, translated_str, UserBuffer};
use crate::task::{current_task, current_user_token};

pub fn sys_write(fd: usize, buf: *const u8, len: usize) -> isize {
    trace!("kernel:pid[{}] sys_write", current_task().unwrap().pid.0);
    let token = current_user_token();
    let task = current_task().unwrap();
    let inner = task.inner_exclusive_access();
    if fd >= inner.fd_table.len() {
        return -1;
    }
    if let Some(file) = &inner.fd_table[fd] {
        if !file.writable() {
            return -1;
        }
        let file = file.clone();
        // release current task TCB manually to avoid multi-borrow
        drop(inner);
        file.write(UserBuffer::new(translated_byte_buffer(token, buf, len))) as isize
    } else {
        -1
    }
}

pub fn sys_read(fd: usize, buf: *const u8, len: usize) -> isize {
    trace!("kernel:pid[{}] sys_read", current_task().unwrap().pid.0);
    let token = current_user_token();
    let task = current_task().unwrap();
    let inner = task.inner_exclusive_access();
    if fd >= inner.fd_table.len() {
        return -1;
    }
    if let Some(file) = &inner.fd_table[fd] {
        let file = file.clone();
        if !file.readable() {
            return -1;
        }
        // release current task TCB manually to avoid multi-borrow
        drop(inner);
        trace!("kernel: sys_read .. file.read");
        file.read(UserBuffer::new(translated_byte_buffer(token, buf, len))) as isize
    } else {
        -1
    }
}

pub fn sys_open(path: *const u8, flags: u32) -> isize {
    trace!("kernel:pid[{}] sys_open", current_task().unwrap().pid.0);
    let task = current_task().unwrap();
    let token = current_user_token();
    let path = translated_str(token, path);
    if let Some(inode) = open_file(path.as_str(), OpenFlags::from_bits(flags).unwrap()) {
        let mut inner = task.inner_exclusive_access();
        let fd = inner.alloc_fd();
        inner.fd_table[fd] = Some(inode);
        fd as isize
    } else {
        -1
    }
}

pub fn sys_close(fd: usize) -> isize {
    trace!("kernel:pid[{}] sys_close", current_task().unwrap().pid.0);
    let task = current_task().unwrap();
    let mut inner = task.inner_exclusive_access();
    if fd >= inner.fd_table.len() {
        return -1;
    }
    if inner.fd_table[fd].is_none() {
        return -1;
    }
    inner.fd_table[fd].take();
    0
}

/// 返回打开的普通文件的 inode 编号和链接数。
pub fn sys_fstat(fd: usize, st: *mut Stat) -> isize {
    let task = current_task().unwrap();
    let inner = task.inner_exclusive_access();
    let Some(stat) = inner.fd_table.get(fd).and_then(Option::as_ref).and_then(|file| file.stat()) else {
        return -1;
    };
    drop(inner);
    let mut bytes = [0; core::mem::size_of::<Stat>()];
    bytes[..8].copy_from_slice(&stat.dev.to_ne_bytes());
    bytes[8..16].copy_from_slice(&stat.ino.to_ne_bytes());
    bytes[16..20].copy_from_slice(&stat.mode.bits().to_ne_bytes());
    bytes[20..24].copy_from_slice(&stat.nlink.to_ne_bytes());
    if copy_to_user(current_user_token(), st as usize, &bytes) { 0 } else { -1 }
}

/// 添加指向同一 inode 的文件名。
pub fn sys_linkat(old_name: *const u8, new_name: *const u8) -> isize {
    let token = current_user_token();
    let Some(old) = read_user_cstr(token, old_name, 28) else { return -1 };
    let Some(new) = read_user_cstr(token, new_name, 28) else { return -1 };
    if ROOT_INODE.link(&old, &new) { 0 } else { -1 }
}

/// 删除一个目录项。
pub fn sys_unlinkat(name: *const u8) -> isize {
    let Some(name) = read_user_cstr(current_user_token(), name, 28) else { return -1 };
    if ROOT_INODE.unlink(&name) { 0 } else { -1 }
}
