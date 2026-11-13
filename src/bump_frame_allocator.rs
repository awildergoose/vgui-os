use x86_64::{
    PhysAddr,
    structures::paging::{FrameAllocator, FrameDeallocator, PageSize, PhysFrame, Size4KiB},
};

pub struct BumpFrameAllocator {
    next: u64,
    end: u64,
    size: u64,
}

impl BumpFrameAllocator {
    #[must_use]
    pub const fn new(start: u64, size: u64) -> Self {
        let next = (start + 4095) & !4095;
        let end = (start + size) & !4095;

        Self {
            next,
            end,
            size: Size4KiB::SIZE,
        }
    }
}

unsafe impl FrameAllocator<Size4KiB> for BumpFrameAllocator {
    fn allocate_frame(&mut self) -> Option<PhysFrame<Size4KiB>> {
        if self.next + self.size > self.end {
            return None;
        }

        let frame = PhysFrame::containing_address(PhysAddr::new(self.next));
        self.next += self.size;
        Some(frame)
    }
}

impl FrameDeallocator<Size4KiB> for BumpFrameAllocator {
    // this is likely never gonna get called but it's worth keeping lol
    unsafe fn deallocate_frame(&mut self, frame: PhysFrame<Size4KiB>) {
        debug_assert!(
            frame.size() == self.size,
            "frame size != expected frame size"
        );
        debug_assert!(self.next > frame.size(), "deallocated a bad frame");

        self.next -= frame.size();
    }
}
