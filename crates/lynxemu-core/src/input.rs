//! Atari Lynx joypad and console button state (`JOYSTICK` `$FCB0` and `SWITCHES` `$FCB1`).

use crate::cart::Rotation;

/// Bitmasks matching Suzy's `JOYSTICK` (`$FCB0`) register (`cc65` `lynx.inc`).
pub mod joy {
    /// D-pad Up.
    pub const UP: u8 = 0x80;
    /// D-pad Down.
    pub const DOWN: u8 = 0x40;
    /// D-pad Left.
    pub const LEFT: u8 = 0x20;
    /// D-pad Right.
    pub const RIGHT: u8 = 0x10;
    /// Option 1 button.
    pub const OPT1: u8 = 0x08;
    /// Option 2 button.
    pub const OPT2: u8 = 0x04;
    /// B (inner) action button.
    pub const B: u8 = 0x02;
    /// A (outer) action button.
    pub const A: u8 = 0x01;
}

/// Bitmasks matching Suzy's `SWITCHES` (`$FCB1`) register (`cc65` `lynx.inc`).
pub mod switch {
    /// Pause button.
    pub const PAUSE: u8 = 0x01;
}

/// Controller state passed into [`crate::Lynx::run_frame`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Input {
    /// Active-high `JOYSTICK` (`$FCB0`) buttons.
    pub joystick: u8,
    /// Active-high `SWITCHES` (`$FCB1`) buttons (Pause).
    pub switches: u8,
}

impl Input {
    /// Rotates the D-pad directions to match a vertically held Lynx (`Rotation::Left` or
    /// `Rotation::Right`) so standard directional inputs match the rotated display.
    #[must_use]
    pub const fn rotated(self, rotation: Rotation) -> Self {
        let j = self.joystick;
        let other = j & 0x0F;
        let dpad = match rotation {
            Rotation::None => j & 0xF0,
            // Screen rotated 90° CCW (dx = y, dy = W - 1 - x):
            // physical Right (+x) moves Up (-dy), physical Left (-x) moves Down (+dy),
            // physical Up (-y) moves Left (-dx), physical Down (+y) moves Right (+dx).
            Rotation::Left => {
                (if j & joy::UP != 0 { joy::RIGHT } else { 0 })
                    | (if j & joy::DOWN != 0 { joy::LEFT } else { 0 })
                    | (if j & joy::LEFT != 0 { joy::UP } else { 0 })
                    | (if j & joy::RIGHT != 0 { joy::DOWN } else { 0 })
            }
            // Screen rotated 90° CW (dx = H - 1 - y, dy = x):
            // physical Left (-x) moves Up (-dy), physical Right (+x) moves Down (+dy),
            // physical Down (+y) moves Left (-dx), physical Up (-y) moves Right (+dx).
            Rotation::Right => {
                (if j & joy::UP != 0 { joy::LEFT } else { 0 })
                    | (if j & joy::DOWN != 0 { joy::RIGHT } else { 0 })
                    | (if j & joy::LEFT != 0 { joy::DOWN } else { 0 })
                    | (if j & joy::RIGHT != 0 { joy::UP } else { 0 })
            }
            // Screen rotated 180°: Up <-> Down and Left <-> Right.
            Rotation::Flipped => {
                (if j & joy::UP != 0 { joy::DOWN } else { 0 })
                    | (if j & joy::DOWN != 0 { joy::UP } else { 0 })
                    | (if j & joy::LEFT != 0 { joy::RIGHT } else { 0 })
                    | (if j & joy::RIGHT != 0 { joy::LEFT } else { 0 })
            }
        };
        Self { joystick: dpad | other, switches: self.switches }
    }
}
