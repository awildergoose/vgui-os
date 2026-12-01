use core::sync::atomic::{AtomicBool, Ordering};

use alloc::{boxed::Box, string::String, sync::Arc, vec::Vec};
use hashbrown::HashMap;
use starpsx_core::Media;
use starpsx_renderer::FrameBuffer;

use crate::{drivers::psx::input::GamepadState, serial_println};

pub struct Emulator {
    shared_state: Arc<SharedState>,
    system: starpsx_core::System,
    show_vram: bool,
    full_speed: bool,
}

impl Emulator {
    #[allow(clippy::missing_errors_doc)]
    pub fn build(
        shared_state: Arc<SharedState>,
        bios: Box<[u8; 0x80000]>,
        cue_content: Vec<u8>,
        files: &HashMap<String, Vec<u8>>,
        memory_card: Option<Vec<u8>>,
        show_vram: bool,
        full_speed: bool,
    ) -> anyhow::Result<Self> {
        let system = build_system(bios, cue_content, files, memory_card)?;

        serial_println!("built System");

        let this = Self {
            shared_state,
            system,
            show_vram,
            full_speed,
        };

        serial_println!("built Emulator");

        Ok(this)
    }

    const fn update_core_gamepad(&mut self, new_state: &GamepadState) {
        let gamepad = self.system.gamepad_mut();
        gamepad.set_buttons(new_state.buttons);
        gamepad.set_analog_mode(new_state.analog_mode);
        gamepad.set_stick_axis(new_state.left_stick, new_state.right_stick);
    }

    pub fn iterate(&mut self, input: Option<GamepadState>) -> Option<FrameBuffer> {
        if let Some(new_state) = input {
            self.update_core_gamepad(&new_state);
        }

        let paused = self.shared_state.is_paused();

        if paused {
            // std::thread::sleep(Duration::from_millis(50));
            return None;
        }

        let system = &mut self.system;

        system.run_frame(self.show_vram);

        if !self.full_speed {
            // for sample in &system.audio_samples {
            //     let _ = prod.try_send(*sample);
            // }
        }

        // Try to save memory_card to disk at the same frequency
        if let Some(fb) = system.frame_buffer.take() {
            return Some(fb);
        }

        None
    }
}

#[derive(Default)]
pub struct SharedState {
    is_paused: AtomicBool,
}

impl SharedState {
    pub fn pause(&self) {
        self.is_paused.store(true, Ordering::Relaxed);
    }

    pub fn resume(&self) {
        self.is_paused.store(false, Ordering::Relaxed);
    }

    pub fn is_paused(&self) -> bool {
        self.is_paused.load(Ordering::Relaxed)
    }
}

fn build_system(
    bios: Box<[u8; 0x80000]>,
    cue_content: Vec<u8>,
    files: &HashMap<String, Vec<u8>>,
    memory_card: Option<Vec<u8>>,
) -> anyhow::Result<starpsx_core::System> {
    let mut builder = starpsx_core::PSXBuilder::new(bios);

    serial_println!("building media");
    builder = builder.with_media(Media::Disc(cue::build_disk(cue_content, files)?));
    serial_println!("built media");

    if let Some(data) = memory_card {
        builder = builder.with_card(load_or_create_card(data)?);
    }

    serial_println!("built system");

    builder.build()
}

fn load_or_create_card(bytes: Vec<u8>) -> anyhow::Result<Box<[u8; 0x20000]>> {
    let bytes = bytes
        .try_into()
        .map_err(|_| anyhow::anyhow!("memory card is wrong size"))?;

    serial_println!("using existing memory card");
    Ok(bytes)
}
