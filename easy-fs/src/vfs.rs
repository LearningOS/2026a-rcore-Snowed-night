use super::{
    block_cache_sync_all, get_block_cache, BlockDevice, DirEntry, DiskInode, DiskInodeType,
    EasyFileSystem, DIRENT_SZ,
};
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use spin::{Mutex, MutexGuard};
/// Virtual filesystem layer over easy-fs
pub struct Inode {
    block_id: usize,
    block_offset: usize,
    fs: Arc<Mutex<EasyFileSystem>>,
    block_device: Arc<dyn BlockDevice>,
}

impl Inode {
    fn insert_entry(&self, root: &mut DiskInode, fs: &mut MutexGuard<EasyFileSystem>, name: &str, id: u32) {
        let mut entry = DirEntry::empty();
        let offset = (0..root.size as usize)
            .step_by(DIRENT_SZ)
            .find(|&offset| {
                root.read_at(offset, entry.as_bytes_mut(), &self.block_device);
                entry.name().is_empty()
            })
            .unwrap_or(root.size as usize);
        self.increase_size((offset + DIRENT_SZ) as u32, root, fs);
        root.write_at(offset, DirEntry::new(name, id).as_bytes(), &self.block_device);
    }

    fn count_links(&self, root: &DiskInode, id: u32) -> u32 {
        let mut entry = DirEntry::empty();
        (0..root.size as usize)
            .step_by(DIRENT_SZ)
            .filter(|&offset| {
                root.read_at(offset, entry.as_bytes_mut(), &self.block_device);
                !entry.name().is_empty() && entry.inode_id() == id
            })
            .count() as u32
    }

    /// 在根目录添加一个指向同一 inode 的目录项。
    pub fn link(&self, old: &str, new: &str) -> bool {
        if new.is_empty() || new.len() > 27 {
            return false;
        }
        let mut fs = self.fs.lock();
        let linked = self.modify_disk_inode(|root| {
            let Some(id) = self.find_inode_id(old, root) else { return false };
            if self.find_inode_id(new, root).is_some() {
                return false;
            }
            self.insert_entry(root, &mut fs, new, id);
            true
        });
        if linked {
            block_cache_sync_all();
        }
        linked
    }

    /// 删除根目录项。最后一个名字和最后一个打开引用都消失后才回收。
    pub fn unlink(&self, name: &str) -> bool {
        if name.is_empty() {
            return false;
        }
        let mut fs = self.fs.lock();
        let removed = self.modify_disk_inode(|root| {
            let mut entry = DirEntry::empty();
            for offset in (0..root.size as usize).step_by(DIRENT_SZ) {
                root.read_at(offset, entry.as_bytes_mut(), &self.block_device);
                if entry.name() == name {
                    let id = entry.inode_id() as u32;
                    root.write_at(offset, DirEntry::empty().as_bytes(), &self.block_device);
                    return Some((id, self.count_links(root, id)));
                }
            }
            None
        });
        let Some((id, links)) = removed else { return false };
        if links == 0 && !fs.opens.contains_key(&id) {
            fs.free_inode(id);
        }
        block_cache_sync_all();
        true
    }

    /// 增加打开此 inode 的文件对象数。
    pub fn retain_open(&self) {
        let mut fs = self.fs.lock();
        let id = fs.inode_id(self.block_id, self.block_offset);
        *fs.opens.entry(id).or_insert(0) += 1;
    }

    /// 释放打开引用，在 inode 已无名字时回收它。
    pub fn release_open(&self, root: &Self) {
        let mut fs = self.fs.lock();
        let id = fs.inode_id(self.block_id, self.block_offset);
        let count = fs.opens.get_mut(&id).unwrap();
        *count -= 1;
        if *count == 0 {
            fs.opens.remove(&id);
            if root.read_disk_inode(|disk| root.count_links(disk, id)) == 0 {
                fs.free_inode(id);
                block_cache_sync_all();
            }
        }
    }

    /// 返回 inode 编号和根目录中指向它的目录项数。
    pub fn stat(&self, root: &Self) -> (u32, u32) {
        let fs = self.fs.lock();
        let id = fs.inode_id(self.block_id, self.block_offset);
        (id, root.read_disk_inode(|disk| root.count_links(disk, id)))
    }

    /// Create a vfs inode
    pub fn new(
        block_id: u32,
        block_offset: usize,
        fs: Arc<Mutex<EasyFileSystem>>,
        block_device: Arc<dyn BlockDevice>,
    ) -> Self {
        Self {
            block_id: block_id as usize,
            block_offset,
            fs,
            block_device,
        }
    }
    /// Call a function over a disk inode to read it
    fn read_disk_inode<V>(&self, f: impl FnOnce(&DiskInode) -> V) -> V {
        get_block_cache(self.block_id, Arc::clone(&self.block_device))
            .lock()
            .read(self.block_offset, f)
    }
    /// Call a function over a disk inode to modify it
    fn modify_disk_inode<V>(&self, f: impl FnOnce(&mut DiskInode) -> V) -> V {
        get_block_cache(self.block_id, Arc::clone(&self.block_device))
            .lock()
            .modify(self.block_offset, f)
    }
    /// Find inode under a disk inode by name
    fn find_inode_id(&self, name: &str, disk_inode: &DiskInode) -> Option<u32> {
        // assert it is a directory
        assert!(disk_inode.is_dir());
        let file_count = (disk_inode.size as usize) / DIRENT_SZ;
        let mut dirent = DirEntry::empty();
        for i in 0..file_count {
            assert_eq!(
                disk_inode.read_at(DIRENT_SZ * i, dirent.as_bytes_mut(), &self.block_device,),
                DIRENT_SZ,
            );
            if !dirent.name().is_empty() && dirent.name() == name {
                return Some(dirent.inode_id() as u32);
            }
        }
        None
    }
    /// Find inode under current inode by name
    pub fn find(&self, name: &str) -> Option<Arc<Inode>> {
        let fs = self.fs.lock();
        self.read_disk_inode(|disk_inode| {
            self.find_inode_id(name, disk_inode).map(|inode_id| {
                let (block_id, block_offset) = fs.get_disk_inode_pos(inode_id);
                Arc::new(Self::new(
                    block_id,
                    block_offset,
                    self.fs.clone(),
                    self.block_device.clone(),
                ))
            })
        })
    }
    /// Increase the size of a disk inode
    fn increase_size(
        &self,
        new_size: u32,
        disk_inode: &mut DiskInode,
        fs: &mut MutexGuard<EasyFileSystem>,
    ) {
        if new_size < disk_inode.size {
            return;
        }
        let blocks_needed = disk_inode.blocks_num_needed(new_size);
        let mut v: Vec<u32> = Vec::new();
        for _ in 0..blocks_needed {
            v.push(fs.alloc_data());
        }
        disk_inode.increase_size(new_size, v, &self.block_device);
    }
    /// Create inode under current inode by name
    pub fn create(&self, name: &str) -> Option<Arc<Inode>> {
        let mut fs = self.fs.lock();
        let op = |root_inode: &DiskInode| {
            // assert it is a directory
            assert!(root_inode.is_dir());
            // has the file been created?
            self.find_inode_id(name, root_inode)
        };
        if name.is_empty() || name.len() > 27 || self.read_disk_inode(op).is_some() {
            return None;
        }
        // create a new file
        // alloc a inode with an indirect block
        let new_inode_id = fs.alloc_inode();
        // initialize inode
        let (new_inode_block_id, new_inode_block_offset) = fs.get_disk_inode_pos(new_inode_id);
        get_block_cache(new_inode_block_id as usize, Arc::clone(&self.block_device))
            .lock()
            .modify(new_inode_block_offset, |new_inode: &mut DiskInode| {
                new_inode.initialize(DiskInodeType::File);
            });
        self.modify_disk_inode(|root_inode| {
            self.insert_entry(root_inode, &mut fs, name, new_inode_id);
        });

        let (block_id, block_offset) = fs.get_disk_inode_pos(new_inode_id);
        block_cache_sync_all();
        // return inode
        Some(Arc::new(Self::new(
            block_id,
            block_offset,
            self.fs.clone(),
            self.block_device.clone(),
        )))
        // release efs lock automatically by compiler
    }
    /// List inodes under current inode
    pub fn ls(&self) -> Vec<String> {
        let _fs = self.fs.lock();
        self.read_disk_inode(|disk_inode| {
            let file_count = (disk_inode.size as usize) / DIRENT_SZ;
            let mut v: Vec<String> = Vec::new();
            for i in 0..file_count {
                let mut dirent = DirEntry::empty();
                assert_eq!(
                    disk_inode.read_at(i * DIRENT_SZ, dirent.as_bytes_mut(), &self.block_device,),
                    DIRENT_SZ,
                );
                if !dirent.name().is_empty() {
                    v.push(String::from(dirent.name()));
                }
            }
            v
        })
    }
    /// Read data from current inode
    pub fn read_at(&self, offset: usize, buf: &mut [u8]) -> usize {
        let _fs = self.fs.lock();
        self.read_disk_inode(|disk_inode| disk_inode.read_at(offset, buf, &self.block_device))
    }
    /// Write data to current inode
    pub fn write_at(&self, offset: usize, buf: &[u8]) -> usize {
        let mut fs = self.fs.lock();
        let size = self.modify_disk_inode(|disk_inode| {
            self.increase_size((offset + buf.len()) as u32, disk_inode, &mut fs);
            disk_inode.write_at(offset, buf, &self.block_device)
        });
        block_cache_sync_all();
        size
    }
    /// Clear the data in current inode
    pub fn clear(&self) {
        let mut fs = self.fs.lock();
        self.modify_disk_inode(|disk_inode| {
            let size = disk_inode.size;
            let data_blocks_dealloc = disk_inode.clear_size(&self.block_device);
            assert!(data_blocks_dealloc.len() == DiskInode::total_blocks(size) as usize);
            for data_block in data_blocks_dealloc.into_iter() {
                fs.dealloc_data(data_block);
            }
        });
        block_cache_sync_all();
    }
}
