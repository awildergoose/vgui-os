use core::{hint::spin_loop, panic::PanicInfo, time::Duration};

use alloc::format;
use limine::{
    BaseRevision, RequestsEndMarker, RequestsStartMarker,
    request::{FramebufferRequest, HhdmRequest, MemmapRequest},
};
use smoltcp::time::Instant;
use x86_64::instructions::hlt;

use crate::{
    cmos::CMOS,
    color::Color,
    framebuffer::{clear_framebuffer, swap_buffers},
    heap_allocator::LockedHeapAllocator,
    serial_println,
    text::{
        draw_text, draw_text_formatted, get_formatted_text_height, get_formatted_text_width,
        get_text_width,
    },
};

#[used]
#[unsafe(link_section = ".requests_start_marker")]
pub static REQUEST_START: RequestsStartMarker = RequestsStartMarker::new();

#[used]
#[unsafe(link_section = ".requests")]
pub static BASE_REVISION: BaseRevision = BaseRevision::new();

#[used]
#[unsafe(link_section = ".requests")]
pub static FRAMEBUFFER_REQUEST: FramebufferRequest = FramebufferRequest::new();

#[used]
#[unsafe(link_section = ".requests")]
pub static MEMORY_MAP_REQUEST: MemmapRequest = MemmapRequest::new();

#[used]
#[unsafe(link_section = ".requests")]
pub static HHDM_REQUEST: HhdmRequest = HhdmRequest::new();

#[used]
#[unsafe(link_section = ".requests_end_marker")]
pub static REQUEST_END: RequestsEndMarker = RequestsEndMarker::new();

#[global_allocator]
static ALLOCATOR: LockedHeapAllocator = LockedHeapAllocator::new();

pub unsafe fn init_allocator(entries: &[&limine::memmap::Entry], hhdm_offset: u64) {
    ALLOCATOR.0.lock().add_entries(entries, hhdm_offset);
}

pub unsafe fn init_temporary_allocator(entry: &limine::memmap::Entry, hhdm_offset: u64) {
    ALLOCATOR.0.lock().init_temporary(entry, hhdm_offset);
}

// if t < 1000 this will be imprecise
pub fn msdelay(t: u64) {
    CMOS.with_mut(|cmos| {
        let start = cmos.get_time();
        let end = start + Duration::from_millis(t);

        while cmos.get_time() < end {
            spin_loop();
        }
    });
}

pub fn get_instant_now() -> Instant {
    // TODO: RTC
    let seconds = CMOS.with_mut(super::cmos::CMOS::get_time).timestamp();
    Instant::from_millis(seconds * 1_000)
}

pub fn halt() -> ! {
    loop {
        hlt();
    }
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    fatal_fail(&format!("PANIC: {info:#?}"));
}

pub fn fatal_fail(big_text: &str) -> ! {
    // Gotta make it die in style B)
    serial_println!();
    serial_println!("{big_text}");

    clear_framebuffer(Color::BLUE);

    let base_y = 125;
    let ttext = "FUCK FUCK FUCK FUCK FUCK FUCK FUCK FUCK FUCK FUCK";
    let tmeasured = get_text_width(ttext);
    let tx = (800 - tmeasured) / 2;

    for y in 0..4 {
        draw_text(tx, base_y + (8 * y), ttext, Color::WHITE);
    }

    let measured = get_formatted_text_width(big_text);
    draw_text_formatted((800 - measured) / 2, base_y + 40, big_text, Color::WHITE);

    let measured_y = get_formatted_text_height(big_text);
    for y in 0..4 {
        draw_text(
            tx,
            measured_y + base_y + 40 + (8 * y) + 16,
            ttext,
            Color::WHITE,
        );
    }

    swap_buffers();
    halt();
}
