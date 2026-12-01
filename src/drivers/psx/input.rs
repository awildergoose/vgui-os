#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GamepadState {
    pub buttons: u16,
    pub left_stick: (u8, u8),
    pub right_stick: (u8, u8),
    pub analog_mode: bool,
}

impl Default for GamepadState {
    fn default() -> Self {
        Self {
            buttons: 0xFFFF,
            left_stick: (0x80, 0x80),
            right_stick: (0x80, 0x80),
            analog_mode: false,
        }
    }
}
