#![feature(str_split_remainder)]
#![feature(abi_x86_interrupt)]
#![feature(core_float_math)]
#![allow(clippy::cast_possible_truncation)]
#![allow(clippy::cast_sign_loss)]
#![allow(clippy::missing_safety_doc)]
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::missing_panics_doc)]
#![allow(clippy::cast_precision_loss)]
#![no_std]
#![no_main]

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::hint::spin_loop;
use limine::memmap::MEMMAP_USABLE;
use log::{info, trace};
use tracing::error;

use pc_keyboard::{KeyCode, KeyState};

use crate::bump_frame_allocator::BumpFrameAllocator;
use crate::cmos::CMOS;
use crate::drivers::net::{NETWORK_STACK, init_network};
use crate::drivers::psx::runner::PsxRunner;
use crate::framebuffer::swap_buffers;
use crate::irc::Irc;
use crate::logger::SERIAL_LOGGER;
use crate::misc::{
    BASE_REVISION, FRAMEBUFFER_REQUEST, HHDM_REQUEST, MEMORY_MAP_REQUEST, get_instant_now, halt,
    init_allocator, init_temporary_allocator,
};
use crate::{
    color::Color,
    framebuffer::{clear_framebuffer, init_fb},
    idt::init_idt,
    keyboard::KEYBOARD,
    mouse::{MouseFlags, init_mouse, poll_mouse},
    text::{draw_char, draw_text},
};

extern crate alloc;

pub mod bump_frame_allocator;
pub mod cmos;
pub mod color;
pub mod drivers;
pub mod font;
pub mod framebuffer;
pub mod heap_allocator;
pub mod idt;
pub mod irc;
pub mod keyboard;
pub mod logger;
pub mod misc;
pub mod mouse;
pub mod ps2;
pub mod serial;
pub mod text;
pub mod wrapped_sync_cell;

#[unsafe(no_mangle)]
#[allow(clippy::too_many_lines)]
pub extern "C" fn _start() -> ! {
    assert!(
        BASE_REVISION.is_supported(),
        "BASE_REVISION is not supported!"
    );

    let hhdm_response = HHDM_REQUEST.response().expect("HHDM unavailable");
    let hhdm_offset = hhdm_response.offset;

    serial_println!("HHDM OK");

    let mmap_response = MEMORY_MAP_REQUEST.response().expect("MMAP unavailable");
    serial_println!(
        "MMAP OK ({} usable entries, {} total entries)",
        mmap_response
            .entries()
            .iter()
            .filter(|entry| entry.type_ == MEMMAP_USABLE)
            .count(),
        mmap_response.entries().iter().count()
    );

    for (index, entry) in mmap_response.entries().iter().enumerate() {
        serial_println!(
            "Entry {index}: base={} length={} type={}",
            entry.base,
            entry.length,
            match entry.type_ {
                limine::memmap::MEMMAP_USABLE => "USABLE",
                limine::memmap::MEMMAP_RESERVED => "RESERVED",
                limine::memmap::MEMMAP_ACPI_RECLAIMABLE => "ACPI_RECLAIMABLE",
                limine::memmap::MEMMAP_ACPI_NVS => "ACPI_NVS",
                limine::memmap::MEMMAP_BAD_MEMORY => "BAD_MEMORY",
                limine::memmap::MEMMAP_BOOTLOADER_RECLAIMABLE => "BOOTLOADER_RECLAIMABLE",
                limine::memmap::MEMMAP_EXECUTABLE_AND_MODULES => "EXECUTABLE_AND_MODULES",
                limine::memmap::MEMMAP_FRAMEBUFFER => "FRAMEBUFFER",
                limine::memmap::MEMMAP_MAPPED_RESERVED => "MAPPED_RESERVED",
                _ => "unknown",
            }
        );
    }

    {
        // first, temporarily use the first usable entry, so we can sort
        let entry = mmap_response
            .entries()
            .iter()
            .find(|entry| entry.type_ == MEMMAP_USABLE)
            .expect("not a single usable memory entry?");

        unsafe {
            init_temporary_allocator(entry, hhdm_offset);
        }

        serial_println!("TEMPORARY HEAP ALLOCATOR OK");
    }

    let mut heap_entries = mmap_response
        .entries()
        .iter()
        .filter(|entry| entry.type_ == MEMMAP_USABLE)
        .copied()
        .collect::<Vec<&limine::memmap::Entry>>();

    tiny_sort::stable::sort_by(&mut heap_entries, |a, b| a.length.cmp(&b.length));

    heap_entries.reverse();

    let frame_entry = heap_entries
        .pop()
        .expect("no usable memory region found for frame allocator");

    for (index, entry) in heap_entries.iter().enumerate() {
        serial_println!(
            "Usable entry {index}: base={} length={}",
            entry.base,
            entry.length,
        );
    }

    serial_println!("FRAME ALLOCATOR BASE: {}", frame_entry.base);
    serial_println!("FRAME ALLOCATOR SIZE: {}", frame_entry.length);

    unsafe {
        init_allocator(&heap_entries, hhdm_offset);
    }

    serial_println!("HEAP ALLOCATOR OK");

    let frame_allocator = Box::leak(Box::new(BumpFrameAllocator::new(
        frame_entry.base,
        frame_entry.length,
    )));

    serial_println!("FRAME ALLOCATOR OK");

    log::set_logger(&SERIAL_LOGGER).expect("setting logger");
    log::set_max_level(log::LevelFilter::Trace);
    info!("LOGGER OK");

    error!("tracing test");

    init_idt();
    info!("IDT OK");

    let response = FRAMEBUFFER_REQUEST
        .response()
        .expect("Framebuffer unavailable");

    let fb = response.framebuffers().first().expect("No framebuffer");

    assert!(
        !(fb.bpp != 32 || fb.memory_model != limine::framebuffer::FRAMEBUFFER_RGB),
        "unexpected fb bp / memory model: bp={} mm={}",
        fb.bpp,
        fb.memory_model
    );

    info!("FB OK");

    init_fb(fb);
    info!("FB INIT");
    clear_framebuffer(Color::GRAY);
    info!("FB CLEAR");

    init_mouse().expect("failed to init mouse");
    info!("MOUSE OK");

    info!("CMOS: {:?}", CMOS.with_mut(cmos::CMOS::get_time));

    init_network(hhdm_offset, frame_allocator);
    info!("NET OK");

    let mut mouse_x = 0u16;
    let mut mouse_y = 0u16;
    let mut mouse_l = false;
    let mut text = String::new();

    let mut irc = Irc::new();
    let mut psx_emulator = PsxRunner::new().expect("PSX runner unavailable");

    serial_println!("psx emulator built");

    loop {
        // update
        {
            let mut ns = NETWORK_STACK.lock();
            let stack = ns.as_mut().unwrap();
            stack.poll(get_instant_now());
        }

        {
            // irc.update();
        }

        // render

        clear_framebuffer(if mouse_l { Color::BLACK } else { Color::GRAY });

        if let Some(key) = KEYBOARD.lock().poll() {
            trace!("key: {key:?}");

            if key.state == KeyState::Down {
                if key.code == KeyCode::Backspace {
                    text.pop();
                } else if key.code == KeyCode::Return {
                    irc.send_message(&text);
                    text.clear();
                } else {
                    let key_str = match key.code {
                        KeyCode::LShift
                        | KeyCode::RShift
                        | KeyCode::RControl
                        | KeyCode::LControl
                        | KeyCode::LAlt => "",
                        KeyCode::OemComma => ",",
                        KeyCode::Spacebar => " ",
                        _ => &format!("{:?}", key.code),
                    };

                    text += key_str;
                }
            }

            if key.code == KeyCode::Escape {
                break;
            }
        }

        if let Some(res) = poll_mouse() {
            trace!("mouse: {res:?}");

            mouse_x = (mouse_x.cast_signed() + res.dx).max(0).min(fb.width as i16) as u16;
            mouse_y = (mouse_y.cast_signed() + res.dy)
                .max(0)
                .min(fb.height as i16) as u16;
            mouse_l = res.flags.contains(MouseFlags::LEFT);
        }

        let t = CMOS.with_mut(cmos::CMOS::get_time);
        draw_text(0, 0, format!("Time: {t:?}"), Color::WHITE);
        // draw_text(0, 32, &irc.text, Color::WHITE);
        // draw_text(8, 600 - 8, &text, Color::GREEN);

        {
            psx_emulator.update();
        }

        draw_char(mouse_x as usize, mouse_y as usize, b'0', Color::ORANGE);
        swap_buffers();

        spin_loop();
    }

    halt()
}
