use core::alloc::GlobalAlloc;

use linked_list_allocator::LockedHeap;
use spinning_top::Spinlock;

pub struct HeapEntry {
    start: usize,
    size: usize,
    allocator: LockedHeap,
}

pub struct LockedHeapAllocator(pub Spinlock<HeapAllocator>);

impl LockedHeapAllocator {
    #[must_use]
    pub const fn new() -> Self {
        Self(Spinlock::new(HeapAllocator::new()))
    }
}

impl Default for LockedHeapAllocator {
    fn default() -> Self {
        Self::new()
    }
}

unsafe impl GlobalAlloc for LockedHeapAllocator {
    unsafe fn alloc(&self, layout: core::alloc::Layout) -> *mut u8 {
        unsafe { self.0.lock().alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: core::alloc::Layout) {
        unsafe { self.0.lock().dealloc(ptr, layout) };
    }
}

pub struct HeapAllocator {
    init: bool,
    temporary_start: usize,
    temporary_size: usize,
    temporary_allocator: LockedHeap,
    entries: [Option<HeapEntry>; 128],
}

impl HeapAllocator {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            init: false,
            temporary_start: 0,
            temporary_size: 0,
            temporary_allocator: LockedHeap::empty(),
            entries: [const { None }; 128],
        }
    }

    pub fn init_temporary(&mut self, entry: &limine::memmap::Entry, hhdm_offset: u64) {
        let start = (entry.base + hhdm_offset) as usize;
        let size = entry.length as usize;

        self.temporary_start = start;
        self.temporary_size = size;

        unsafe {
            self.temporary_allocator.lock().init(start as *mut u8, size);
        }
    }

    pub fn add_entries(&mut self, entries: &[&limine::memmap::Entry], hhdm_offset: u64) {
        for (index, entry) in entries.iter().enumerate() {
            let physical_start = entry.base;
            let size = entry.length as usize;

            let start = (physical_start + hhdm_offset) as usize;
            let virtual_start = start as *mut u8;

            self.entries[index] = Some(HeapEntry {
                start,
                size,
                allocator: unsafe { LockedHeap::new(virtual_start, size) },
            });
        }

        self.init = true;
    }
}

unsafe impl GlobalAlloc for HeapAllocator {
    #[track_caller]
    unsafe fn alloc(&self, layout: core::alloc::Layout) -> *mut u8 {
        // serial_println!(
        //     "alloc {}: {}",
        //     layout.size(),
        //     core::panic::Location::caller()
        // );
        if !self.init {
            return unsafe { self.temporary_allocator.alloc(layout) };
        }

        for entry in self.entries.iter().flatten() {
            let ptr = unsafe { entry.allocator.alloc(layout) };

            if !ptr.is_null() {
                return ptr;
            }
        }

        core::ptr::null_mut()
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: core::alloc::Layout) {
        let address = ptr.addr();

        if address >= self.temporary_start
            && address < self.temporary_start.saturating_add(self.temporary_size)
        {
            unsafe { self.temporary_allocator.dealloc(ptr, layout) };
            return;
        }

        for entry in self.entries.iter().flatten() {
            if address >= entry.start && address < entry.start.saturating_add(entry.size) {
                unsafe { entry.allocator.dealloc(ptr, layout) };

                return;
            }
        }

        panic!("deallocating a pointer out of our heap?");
    }
}

impl Default for HeapAllocator {
    fn default() -> Self {
        Self::new()
    }
}
