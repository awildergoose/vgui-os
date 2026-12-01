use alloc::boxed::Box;
use alloc::vec;
use alloc::{sync::Arc, vec::Vec};
use anyhow::Context;
use hashbrown::HashMap;
use log::info;

use crate::{
    drivers::psx::{
        emulator::{Emulator, SharedState},
        rescaler::nearest_scale,
    },
    framebuffer::{
        Surface, get_framebuffer_height, get_framebuffer_surface_mut, get_framebuffer_width,
    },
};

pub struct PsxRunner {
    emu: Emulator,
    last_frame: Surface,
}

impl PsxRunner {
    pub fn new() -> anyhow::Result<Self> {
        let shared_state = Arc::new(SharedState::default());
        let bios: Box<[u8; 0x80000]> = include_bytes!("./bin/bios.bin")
            .to_vec()
            .into_boxed_slice()
            .try_into()
            .expect("i guess not");

        let cue_content = Vec::from(include_bytes!(
            "../../../roms/Resident Evil (USA)/Resident Evil (USA).cue"
        ));

        // we do this so my pc doesn't implode everytime clippy runs
        let mut files = HashMap::new();
        #[cfg(not(clippy))]
        let data = vec![0; 1_000];
        #[cfg(clippy)]
        let data = vec![0; 1_000]; // include_bytes!("../../../roms/Resident Evil (USA)/Resident Evil (USA).bin").into();

        files.insert("Resident Evil (USA).bin".into(), data);

        info!("inserted file");

        let emu = Emulator::build(shared_state, bios, cue_content, &files, None, false, false)
            .context("failed to build emulator")?;

        info!("emulator built");

        Ok(Self {
            emu,
            last_frame: Surface::new_empty(get_framebuffer_width(), get_framebuffer_height() - 100),
        })
    }

    pub fn update(&mut self) {
        let input = None;
        let new_frame = self.emu.iterate(input);

        if let Some(frame) = new_frame {
            nearest_scale(
                &frame.rgba,
                frame.resolution[0],
                frame.resolution[1],
                unsafe { &mut *self.last_frame.rgba },
                self.last_frame.width,
                self.last_frame.height,
            );
        }

        // let's just directly draw this!
        get_framebuffer_surface_mut().blit_from(&self.last_frame, 0, 100);
    }
}
