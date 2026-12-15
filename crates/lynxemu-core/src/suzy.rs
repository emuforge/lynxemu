//! Atari Lynx Suzy ASIC (`$FC00–$FCFF`): 16-bit hardware multiply/divide math coprocessor,
//! SCB linked-list sprite blitter (literal & packed/RLE, 1–4 bpp, scaling, stretching, tilting,
//! 4 quadrants, all 8 sprite types, collision depository), joypad/switches, and cartridge bus.
//!
//! Written from public Atari Lynx hardware documentation (Epyx/Atari Lynx Hardware Reference,
//! `cc65` `asminc/lynx.inc`, and `cc65` `src/sp65/lynxsprite.c`).

use forge_state::{StateIo, Stateful};

use crate::cart::Cartridge;
use crate::input::Input;
use crate::mikey::{SCREEN_HEIGHT, SCREEN_WIDTH};

/// Suzy register & sprite/math engine state.
#[derive(Clone, Debug)]
pub struct Suzy {
    /// `TMPADR` (`$FC00–$FC01`).
    pub tmpadr: u16,
    /// `TILTACUM` (`$FC02–$FC03`).
    pub tiltacum: u16,
    /// `HOFF` (`$FC04–$FC05`, signed 16-bit).
    pub hoff: i16,
    /// `VOFF` (`$FC06–$FC07`, signed 16-bit).
    pub voff: i16,
    /// `VIDBAS` (`$FC08–$FC09`).
    pub vidbas: u16,
    /// `COLLBAS` (`$FC0A–$FC0B`).
    pub collbas: u16,
    /// `VIDADR` (`$FC0C–$FC0D`).
    pub vidadr: u16,
    /// `COLLADR` (`$FC0E–$FC0F`).
    pub colladr: u16,
    /// `SCBNEXT` (`$FC10–$FC11`).
    pub scbnext: u16,
    /// `SPRDLINE` (`$FC12–$FC13`).
    pub sprdline: u16,
    /// `HPOSSTRT` (`$FC14–$FC15`, signed 16-bit).
    pub hposstrt: i16,
    /// `VPOSSTRT` (`$FC16–$FC17`, signed 16-bit).
    pub vposstrt: i16,
    /// `SPRHSIZ` (`$FC18–$FC19`, 8.8 fixed-point).
    pub sprhsiz: u16,
    /// `SPRVSIZ` (`$FC1A–$FC1B`, 8.8 fixed-point).
    pub sprvsiz: u16,
    /// `STRETCH` (`$FC1C–$FC1D`, signed 8.8 fixed-point).
    pub stretch: i16,
    /// `TILT` (`$FC1E–$FC1F`, signed 8.8 fixed-point).
    pub tilt: i16,
    /// `SPRDOFF` (`$FC20–$FC21`).
    pub sprdoff: u16,
    /// `SPRVPOS` (`$FC22–$FC23`).
    pub sprvpos: u16,
    /// `COLLOFF` (`$FC24–$FC25`).
    pub colloff: u16,
    /// `VSIZACUM` (`$FC26–$FC27`).
    pub vsizacum: u16,
    /// `HSIZOFF` (`$FC28–$FC29`).
    pub hsizoff: u16,
    /// `VSIZOFF` (`$FC2A–$FC2B`).
    pub vsizoff: u16,
    /// `SCBADR` (`$FC2C–$FC2D`).
    pub scbadr: u16,
    /// `PROCADR` (`$FC2E–$FC2F`).
    pub procadr: u16,

    // Hardware math registers (`$FC52–$FC6F`)
    /// `MATHD` (`$FC52`)..`MATHA` (`$FC55`) = 32-bit `ABCD` (`a`=MSB, `d`=LSB).
    pub math_a: u8,
    /// `MATHB` (`$FC54`).
    pub math_b: u8,
    /// `MATHC` (`$FC53`).
    pub math_c: u8,
    /// `MATHD` (`$FC52`).
    pub math_d: u8,
    /// `MATHN` (`$FC57`, divisor high) and `MATHP` (`$FC56`, divisor low).
    pub math_n: u8,
    /// `MATHP` (`$FC56`).
    pub math_p: u8,
    /// `MATHE` (`$FC63`)..`MATHH` (`$FC60`) = 32-bit `EFGH` (`e`=MSB, `h`=LSB).
    pub math_e: u8,
    /// `MATHF` (`$FC62`).
    pub math_f: u8,
    /// `MATHG` (`$FC61`).
    pub math_g: u8,
    /// `MATHH` (`$FC60`).
    pub math_h: u8,
    /// `MATHJ` (`$FC6F`)..`MATHM` (`$FC6C`) = 32-bit `JKLM` (`j`=MSB, `m`=LSB).
    pub math_j: u8,
    /// `MATHK` (`$FC6E`).
    pub math_k: u8,
    /// `MATHL` (`$FC6D`).
    pub math_l: u8,
    /// `MATHM` (`$FC6C`).
    pub math_m: u8,
    /// Sign latches for signed multiplication (`SIGNMATH`).
    pub sign_ab: bool,
    /// Sign latch for `CD`.
    pub sign_cd: bool,
    /// `SPRSYS` status flags.
    pub math_warning: bool,
    /// `SPRSYS` math carry flag.
    pub math_carry: bool,

    // Sprite engine control
    /// `SPRCTL0` (`$FC80`).
    pub sprctl0: u8,
    /// `SPRCTL1` (`$FC81`).
    pub sprctl1: u8,
    /// `SPRCOLL` (`$FC82`).
    pub sprcoll: u8,
    /// `SPRINIT` (`$FC83`).
    pub sprinit: u8,
    /// `SUZYBUSEN` (`$FC90`).
    pub suzybusen: u8,
    /// `SPRGO` (`$FC91`).
    pub sprgo: u8,
    /// `SPRSYS` (`$FC92`) write control bits (`SIGNMATH`, `ACCUMULATE`, `NO_COLLIDE`, `VSTRETCH`, `LEFTHAND`, `SPRITESTOP`).
    pub sprsys_write: u8,
    /// `UNSAFE_ACCESS` status flag.
    pub unsafe_access: bool,
    /// Current 16-entry 4-bit sprite pen palette (reused across SCBs when `REUSEPAL` is set).
    pub pen_index: [u8; 16],
    /// Pending master ticks Suzy consumed during the last sprite paint (for timing accounting).
    pub pending_ticks: u32,
    /// Current joypad & switch input.
    pub input: Input,
    /// Count of SCBs drawn (for diagnostics).
    pub scbs_drawn: u64,
}

impl Default for Suzy {
    fn default() -> Self {
        Self::new()
    }
}

impl Suzy {
    /// Creates a freshly reset Suzy.
    #[must_use]
    pub fn new() -> Self {
        let mut s = Self {
            tmpadr: 0,
            tiltacum: 0,
            hoff: 0,
            voff: 0,
            vidbas: 0,
            collbas: 0,
            vidadr: 0,
            colladr: 0,
            scbnext: 0,
            sprdline: 0,
            hposstrt: 0,
            vposstrt: 0,
            sprhsiz: 0x0100,
            sprvsiz: 0x0100,
            stretch: 0,
            tilt: 0,
            sprdoff: 0,
            sprvpos: 0,
            colloff: 0,
            vsizacum: 0,
            hsizoff: 0x007F,
            vsizoff: 0x007F,
            scbadr: 0,
            procadr: 0,
            math_a: 0,
            math_b: 0,
            math_c: 0,
            math_d: 0,
            math_n: 0,
            math_p: 0,
            math_e: 0,
            math_f: 0,
            math_g: 0,
            math_h: 0,
            math_j: 0,
            math_k: 0,
            math_l: 0,
            math_m: 0,
            sign_ab: false,
            sign_cd: false,
            math_warning: false,
            math_carry: false,
            sprctl0: 0,
            sprctl1: 0,
            sprcoll: 0,
            sprinit: 0,
            suzybusen: 0,
            sprgo: 0,
            sprsys_write: 0,
            unsafe_access: false,
            pen_index: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
            pending_ticks: 0,
            input: Input::default(),
            scbs_drawn: 0,
        };
        s.reset();
        s
    }

    /// Resets Suzy to power-on/post-boot defaults.
    pub fn reset(&mut self) {
        self.tmpadr = 0;
        self.tiltacum = 0;
        self.hoff = 0;
        self.voff = 0;
        self.vidbas = 0;
        self.collbas = 0;
        self.vidadr = 0;
        self.colladr = 0;
        self.scbnext = 0;
        self.sprdline = 0;
        self.hposstrt = 0;
        self.vposstrt = 0;
        self.sprhsiz = 0x0100;
        self.sprvsiz = 0x0100;
        self.stretch = 0;
        self.tilt = 0;
        self.sprdoff = 0;
        self.sprvpos = 0;
        self.colloff = 0;
        self.vsizacum = 0;
        self.hsizoff = 0x007F;
        self.vsizoff = 0x007F;
        self.scbadr = 0;
        self.procadr = 0;
        self.math_a = 0;
        self.math_b = 0;
        self.math_c = 0;
        self.math_d = 0;
        self.math_n = 0;
        self.math_p = 0;
        self.math_e = 0;
        self.math_f = 0;
        self.math_g = 0;
        self.math_h = 0;
        self.math_j = 0;
        self.math_k = 0;
        self.math_l = 0;
        self.math_m = 0;
        self.sign_ab = false;
        self.sign_cd = false;
        self.math_warning = false;
        self.math_carry = false;
        self.sprctl0 = 0;
        self.sprctl1 = 0;
        self.sprcoll = 0;
        self.sprinit = 0;
        self.suzybusen = 0x01;
        self.sprgo = 0;
        self.sprsys_write = 0;
        self.unsafe_access = false;
        self.pen_index = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
        self.pending_ticks = 0;
        self.scbs_drawn = 0;
    }

    /// Returns the current `JOYSTICK` (`$FCB0`) readback without mutating state (for wait-loop analysis).
    #[inline]
    #[must_use]
    pub const fn peek_joystick(&self) -> u8 {
        let j = self.input.joystick;
        if self.sprsys_write & 0x08 != 0 {
            ((j & 0xA0) >> 1) | ((j & 0x50) << 1) | (j & 0x0F)
        } else {
            j
        }
    }

    /// Reads a Suzy register (`$FC00–$FCFF`).
    pub fn read(&mut self, addr: u16, cart: &mut Cartridge) -> u8 {
        match addr & 0xFF {
            0x00 => self.tmpadr as u8,
            0x01 => (self.tmpadr >> 8) as u8,
            0x02 => self.tiltacum as u8,
            0x03 => (self.tiltacum >> 8) as u8,
            0x04 => self.hoff as u8,
            0x05 => (self.hoff >> 8) as u8,
            0x06 => self.voff as u8,
            0x07 => (self.voff >> 8) as u8,
            0x08 => self.vidbas as u8,
            0x09 => (self.vidbas >> 8) as u8,
            0x0A => self.collbas as u8,
            0x0B => (self.collbas >> 8) as u8,
            0x0C => self.vidadr as u8,
            0x0D => (self.vidadr >> 8) as u8,
            0x0E => self.colladr as u8,
            0x0F => (self.colladr >> 8) as u8,
            0x10 => self.scbnext as u8,
            0x11 => (self.scbnext >> 8) as u8,
            0x12 => self.sprdline as u8,
            0x13 => (self.sprdline >> 8) as u8,
            0x14 => self.hposstrt as u8,
            0x15 => (self.hposstrt >> 8) as u8,
            0x16 => self.vposstrt as u8,
            0x17 => (self.vposstrt >> 8) as u8,
            0x18 => self.sprhsiz as u8,
            0x19 => (self.sprhsiz >> 8) as u8,
            0x1A => self.sprvsiz as u8,
            0x1B => (self.sprvsiz >> 8) as u8,
            0x1C => self.stretch as u8,
            0x1D => (self.stretch >> 8) as u8,
            0x1E => self.tilt as u8,
            0x1F => (self.tilt >> 8) as u8,
            0x20 => self.sprdoff as u8,
            0x21 => (self.sprdoff >> 8) as u8,
            0x22 => self.sprvpos as u8,
            0x23 => (self.sprvpos >> 8) as u8,
            0x24 => self.colloff as u8,
            0x25 => (self.colloff >> 8) as u8,
            0x26 => self.vsizacum as u8,
            0x27 => (self.vsizacum >> 8) as u8,
            0x28 => self.hsizoff as u8,
            0x29 => (self.hsizoff >> 8) as u8,
            0x2A => self.vsizoff as u8,
            0x2B => (self.vsizoff >> 8) as u8,
            0x2C => self.scbadr as u8,
            0x2D => (self.scbadr >> 8) as u8,
            0x2E => self.procadr as u8,
            0x2F => (self.procadr >> 8) as u8,
            0x52 => self.math_d,
            0x53 => self.math_c,
            0x54 => self.math_b,
            0x55 => self.math_a,
            0x56 => self.math_p,
            0x57 => self.math_n,
            0x60 => self.math_h,
            0x61 => self.math_g,
            0x62 => self.math_f,
            0x63 => self.math_e,
            0x6C => self.math_m,
            0x6D => self.math_l,
            0x6E => self.math_k,
            0x6F => self.math_j,
            0x88 => 0x01, // SUZYHREV
            0x89 => 0xFF, // SUZYSREV
            0x90 => self.suzybusen,
            0x91 => self.sprgo,
            0x92 => {
                // SPRSYS read:
                // bit 7: MATHWORKING (0)
                // bit 6: MATHWARNING
                // bit 5: MATHCARRY
                // bit 4: VSTRETCHING
                // bit 3: LEFTHANDED
                // bit 2: UNSAFE_ACCESS
                // bit 1: SPRITETOSTOP
                // bit 0: SPRITEWORKING (0 when completed)
                (u8::from(self.math_warning) << 6)
                    | (u8::from(self.math_carry) << 5)
                    | (self.sprsys_write & 0x18)
                    | (u8::from(self.unsafe_access) << 2)
                    | (self.sprsys_write & 0x02)
            }
            0xB0 => {
                // JOYSTICK ($FCB0): bits 7..4 = Up, Down, Left, Right; bits 3..0 = Opt1, Opt2, B, A.
                // On Atari Lynx Suzy silicon (confirmed on Atari's Lynx II Production Test Program,
                // Batman Returns, Block Out, and homebrew T-Tris), SPRSYS ($FC92) bit 3 (LEFTHAND)
                // swaps Up<->Down (bits 7<->6) and Left<->Right (bits 5<->4) while leaving action
                // and option buttons (bits 3..0) unchanged.
                self.peek_joystick()
            }
            0xB1 => self.input.switches & 0x01,
            0xB2 => cart.read_bank0(),
            0xB3 => cart.read_bank1(),
            _ => 0xFF,
        }
    }

    /// Writes a Suzy register (`$FC00–$FCFF`). May execute hardware math or sprite painting.
    pub fn write(&mut self, addr: u16, value: u8, ram: &mut [u8; 0x10000], cart: &mut Cartridge) {
        match addr & 0xFF {
            0x00 => self.tmpadr = set_lo(self.tmpadr, value),
            0x01 => self.tmpadr = set_hi(self.tmpadr, value),
            0x02 => self.tiltacum = set_lo(self.tiltacum, value),
            0x03 => self.tiltacum = set_hi(self.tiltacum, value),
            0x04 => self.hoff = set_lo(self.hoff as u16, value) as i16,
            0x05 => self.hoff = set_hi(self.hoff as u16, value) as i16,
            0x06 => self.voff = set_lo(self.voff as u16, value) as i16,
            0x07 => self.voff = set_hi(self.voff as u16, value) as i16,
            0x08 => self.vidbas = set_lo(self.vidbas, value),
            0x09 => self.vidbas = set_hi(self.vidbas, value),
            0x0A => self.collbas = set_lo(self.collbas, value),
            0x0B => self.collbas = set_hi(self.collbas, value),
            0x0C => self.vidadr = set_lo(self.vidadr, value),
            0x0D => self.vidadr = set_hi(self.vidadr, value),
            0x0E => self.colladr = set_lo(self.colladr, value),
            0x0F => self.colladr = set_hi(self.colladr, value),
            0x10 => self.scbnext = set_lo(self.scbnext, value),
            0x11 => self.scbnext = set_hi(self.scbnext, value),
            0x12 => self.sprdline = set_lo(self.sprdline, value),
            0x13 => self.sprdline = set_hi(self.sprdline, value),
            0x14 => self.hposstrt = set_lo(self.hposstrt as u16, value) as i16,
            0x15 => self.hposstrt = set_hi(self.hposstrt as u16, value) as i16,
            0x16 => self.vposstrt = set_lo(self.vposstrt as u16, value) as i16,
            0x17 => self.vposstrt = set_hi(self.vposstrt as u16, value) as i16,
            0x18 => self.sprhsiz = set_lo(self.sprhsiz, value),
            0x19 => self.sprhsiz = set_hi(self.sprhsiz, value),
            0x1A => self.sprvsiz = set_lo(self.sprvsiz, value),
            0x1B => self.sprvsiz = set_hi(self.sprvsiz, value),
            0x1C => self.stretch = set_lo(self.stretch as u16, value) as i16,
            0x1D => self.stretch = set_hi(self.stretch as u16, value) as i16,
            0x1E => self.tilt = set_lo(self.tilt as u16, value) as i16,
            0x1F => self.tilt = set_hi(self.tilt as u16, value) as i16,
            0x20 => self.sprdoff = set_lo(self.sprdoff, value),
            0x21 => self.sprdoff = set_hi(self.sprdoff, value),
            0x22 => self.sprvpos = set_lo(self.sprvpos, value),
            0x23 => self.sprvpos = set_hi(self.sprvpos, value),
            0x24 => self.colloff = set_lo(self.colloff, value),
            0x25 => self.colloff = set_hi(self.colloff, value),
            0x26 => self.vsizacum = set_lo(self.vsizacum, value),
            0x27 => self.vsizacum = set_hi(self.vsizacum, value),
            0x28 => self.hsizoff = set_lo(self.hsizoff, value),
            0x29 => self.hsizoff = set_hi(self.hsizoff, value),
            0x2A => self.vsizoff = set_lo(self.vsizoff, value),
            0x2B => self.vsizoff = set_hi(self.vsizoff, value),
            0x2C => self.scbadr = set_lo(self.scbadr, value),
            0x2D => self.scbadr = set_hi(self.scbadr, value),
            0x2E => self.procadr = set_lo(self.procadr, value),
            0x2F => self.procadr = set_hi(self.procadr, value),

            // Hardware math registers: writing low byte clears high byte of its pair.
            0x52 => {
                self.math_d = value;
                self.math_c = 0;
                self.sign_cd = false;
            }
            0x53 => {
                self.math_c = value;
                if self.signed_math() {
                    let cd = u16::from_be_bytes([self.math_c, self.math_d]);
                    if cd & 0x8000 != 0 {
                        let mag = (!cd).wrapping_add(1);
                        [self.math_c, self.math_d] = mag.to_be_bytes();
                        self.sign_cd = true;
                    } else {
                        self.sign_cd = false;
                    }
                } else {
                    self.sign_cd = false;
                }
            }
            0x54 => {
                self.math_b = value;
                self.math_a = 0;
                self.sign_ab = false;
            }
            0x55 => {
                self.math_a = value;
                if self.signed_math() {
                    let ab = u16::from_be_bytes([self.math_a, self.math_b]);
                    if ab & 0x8000 != 0 {
                        let mag = (!ab).wrapping_add(1);
                        [self.math_a, self.math_b] = mag.to_be_bytes();
                        self.sign_ab = true;
                    } else {
                        self.sign_ab = false;
                    }
                } else {
                    self.sign_ab = false;
                }
                self.do_multiply();
            }
            0x56 => {
                self.math_p = value;
                self.math_n = 0;
            }
            0x57 => self.math_n = value,
            0x60 => {
                self.math_h = value;
                self.math_g = 0;
            }
            0x61 => self.math_g = value,
            0x62 => {
                self.math_f = value;
                self.math_e = 0;
            }
            0x63 => {
                self.math_e = value;
                self.do_divide();
            }
            0x6C => {
                self.math_m = value;
                self.math_l = 0;
            }
            0x6D => self.math_l = value,
            0x6E => {
                self.math_k = value;
                self.math_j = 0;
            }
            0x6F => self.math_j = value,

            0x80 => self.sprctl0 = value,
            0x81 => self.sprctl1 = value,
            0x82 => self.sprcoll = value,
            0x83 => self.sprinit = value,
            0x90 => self.suzybusen = value,
            0x91 => {
                self.sprgo = value;
                if value & 0x01 != 0 && self.suzybusen & 0x01 != 0 {
                    self.paint_sprites(ram);
                }
            }
            0x92 => {
                if value & 0x04 != 0 {
                    self.unsafe_access = false;
                }
                self.sprsys_write = value & 0xFA;
            }
            0xB2 | 0xB3 => cart.write_cart(value),
            _ => {}
        }
    }

    #[inline]
    fn signed_math(&self) -> bool {
        self.sprsys_write & 0x80 != 0
    }

    #[inline]
    fn accumulate_math(&self) -> bool {
        self.sprsys_write & 0x40 != 0
    }

    #[inline]
    fn no_collide_global(&self) -> bool {
        self.sprsys_write & 0x20 != 0
    }

    #[inline]
    fn vstretch_enabled(&self) -> bool {
        self.sprsys_write & 0x10 != 0
    }

    fn do_multiply(&mut self) {
        self.math_warning = false;
        self.math_carry = false;

        let ab = u32::from(u16::from_be_bytes([self.math_a, self.math_b]));
        let cd = u32::from(u16::from_be_bytes([self.math_c, self.math_d]));
        let mut prod = ab.wrapping_mul(cd);

        let neg = self.signed_math() && (self.sign_ab ^ self.sign_cd) && prod != 0;
        if neg {
            prod = (!prod).wrapping_add(1);
        }

        [self.math_e, self.math_f, self.math_g, self.math_h] = prod.to_be_bytes();

        if self.accumulate_math() {
            let acc = u32::from_be_bytes([self.math_j, self.math_k, self.math_l, self.math_m]);
            let (sum, carry) = acc.overflowing_add(prod);
            [self.math_j, self.math_k, self.math_l, self.math_m] = sum.to_be_bytes();
            self.math_carry = carry;
            if self.signed_math() {
                let overflow = ((acc ^ sum) & (prod ^ sum) & 0x8000_0000) != 0;
                self.math_warning = overflow;
            } else {
                self.math_warning = carry;
            }
        }
    }

    fn do_divide(&mut self) {
        self.math_warning = false;
        self.math_carry = false;

        let efgh = u32::from_be_bytes([self.math_e, self.math_f, self.math_g, self.math_h]);
        let np = u32::from(u16::from_be_bytes([self.math_n, self.math_p]));
        if let Some(quot) = efgh.checked_div(np) {
            let rem = efgh % np;
            [self.math_a, self.math_b, self.math_c, self.math_d] = quot.to_be_bytes();
            [self.math_j, self.math_k, self.math_l, self.math_m] = rem.to_be_bytes();
            self.math_carry = rem != 0;
        } else {
            self.math_a = 0xFF;
            self.math_b = 0xFF;
            self.math_c = 0xFF;
            self.math_d = 0xFF;
            self.math_j = 0;
            self.math_k = 0;
            self.math_l = 0;
            self.math_m = 0;
            self.math_warning = true;
            self.math_carry = true;
        }
    }

    /// Walks the SCB linked list starting at `SCBNEXT` and renders all sprites into `ram`.
    fn paint_sprites(&mut self, ram: &mut [u8; 0x10000]) {
        let mut scb_count = 0u32;
        let mut pixels_touched = 0u32;
        let ever_on_enabled = self.sprgo & 0x04 != 0;

        while (self.scbnext & 0xFF00) != 0 && scb_count < 16_384 {
            if self.sprsys_write & 0x02 != 0 {
                break; // SPRITESTOP requested
            }
            scb_count += 1;
            self.scbs_drawn = self.scbs_drawn.wrapping_add(1);

            self.scbadr = self.scbnext;
            let mut ptr = self.scbadr;

            self.sprctl0 = read_ram_u8(ram, &mut ptr);
            self.sprctl1 = read_ram_u8(ram, &mut ptr);
            self.sprcoll = read_ram_u8(ram, &mut ptr);
            self.scbnext = read_ram_u16(ram, &mut ptr);

            if self.sprctl1 & 0x04 != 0 {
                // SKIP bit set
                continue;
            }

            self.sprdline = read_ram_u16(ram, &mut ptr);
            self.hposstrt = read_ram_u16(ram, &mut ptr) as i16;
            self.vposstrt = read_ram_u16(ram, &mut ptr) as i16;

            let reload = (self.sprctl1 >> 4) & 0x03;
            match reload {
                1 => {
                    self.sprhsiz = read_ram_u16(ram, &mut ptr);
                    self.sprvsiz = read_ram_u16(ram, &mut ptr);
                    self.stretch = 0;
                    self.tilt = 0;
                }
                2 => {
                    self.sprhsiz = read_ram_u16(ram, &mut ptr);
                    self.sprvsiz = read_ram_u16(ram, &mut ptr);
                    self.stretch = read_ram_u16(ram, &mut ptr) as i16;
                    self.tilt = 0;
                }
                3 => {
                    self.sprhsiz = read_ram_u16(ram, &mut ptr);
                    self.sprvsiz = read_ram_u16(ram, &mut ptr);
                    self.stretch = read_ram_u16(ram, &mut ptr) as i16;
                    self.tilt = read_ram_u16(ram, &mut ptr) as i16;
                }
                _ => {
                    self.stretch = 0;
                    self.tilt = 0;
                }
            }

            if self.sprctl1 & 0x08 == 0 {
                // Load pen index table (1/2/4/8 bytes for 1/2/3/4 bpp, high nibble first).
                let bpp = ((self.sprctl0 >> 6) & 0x03) + 1;
                let pen_bytes = 1usize << (bpp - 1);
                for i in 0..pen_bytes {
                    let b = read_ram_u8(ram, &mut ptr);
                    self.pen_index[i * 2] = b >> 4;
                    self.pen_index[i * 2 + 1] = b & 0x0F;
                }
            }

            let drawn = self.render_one_sprite(ram, ever_on_enabled);
            pixels_touched = pixels_touched.saturating_add(drawn);
        }

        // Approximate Suzy bus hold cycles (16 MHz ticks).
        self.pending_ticks = self.pending_ticks.saturating_add(scb_count * 64 + pixels_touched * 4);
    }

    fn render_one_sprite(&mut self, ram: &mut [u8; 0x10000], ever_on_enabled: bool) -> u32 {
        let bpp = ((self.sprctl0 >> 6) & 0x03) + 1;
        let hflip = self.sprctl0 & 0x20 != 0;
        let vflip = self.sprctl0 & 0x10 != 0;
        let spr_type = self.sprctl0 & 0x07;
        let literal_mode = self.sprctl1 & 0x80 != 0;
        let draw_up = self.sprctl1 & 0x02 != 0;
        let draw_left = self.sprctl1 & 0x01 != 0;
        let collide_enabled = !self.no_collide_global() && (self.sprcoll & 0x20 == 0);
        let coll_id = self.sprcoll & 0x0F;

        // Hardware quadrant cycle (counter-clockwise, per Epyx manual & cc65 lynxsprite.c):
        // 0 = Down-Right (+1, +1), 1 = Up-Right (+1, -1),
        // 2 = Up-Left (-1, -1),   3 = Down-Left (-1, +1).
        let start_quad: u8 = match (draw_up, draw_left) {
            (false, false) => 0,
            (true, false) => 1,
            (true, true) => 2,
            (false, true) => 3,
        };

        let init_hsiz = self.sprhsiz;
        let init_vsiz = self.sprvsiz;
        let base_x = i32::from(self.hposstrt) - i32::from(self.hoff);
        let base_y = i32::from(self.vposstrt) - i32::from(self.voff);

        let mut quad_step: u8 = 0;
        let mut fred: u8 = 0;
        let mut ever_on = false;
        let mut pixels_drawn = 0u32;

        // Current quadrant state
        let mut cur_hsiz = init_hsiz;
        let mut cur_vsiz = init_vsiz;
        let mut tilt_acum: i32 = 0;

        let setup_quad = |q_step: u8| -> (i32, i32, i32, i32, u32, u32) {
            let q = (start_quad + q_step) & 3;
            let (ldx, ldy, ox, oy) = match q {
                0 => (1, 1, 0, 0),
                1 => (1, -1, 0, -1),
                2 => (-1, -1, -1, -1),
                _ => (-1, 1, -1, 0),
            };
            // On initial quadrant, no -1 offset is applied; subsequent quadrants step off axis.
            let (ax, ay) = if q_step == 0 {
                (0, 0)
            } else {
                let (s_ldx, s_ldy) = match start_quad {
                    0 => (1, 1),
                    1 => (1, -1),
                    2 => (-1, -1),
                    _ => (-1, 1),
                };
                let adj_x = if ldx != s_ldx { ldx } else { 0 };
                let adj_y = if ldy != s_ldy { ldy } else { 0 };
                let _ = (ox, oy);
                (adj_x, adj_y)
            };
            let sx = if hflip { -1 } else { 1 };
            let sy = if vflip { -1 } else { 1 };
            let dx = ldx * sx;
            let dy = ldy * sy;
            let x = base_x + ax * sx;
            let y = base_y + ay * sy;
            let h_init = if ax == 0 { u32::from(self.hsizoff) } else { 0 };
            let v_init = if ay == 0 { u32::from(self.vsizoff) } else { 0 };
            (x, y, dx, dy, h_init, v_init)
        };

        let (mut cur_x, mut cur_y, mut dx, mut dy, mut h_init, mut v_acum) = setup_quad(0);
        let mut line_ptr = self.sprdline;
        let mut line_buf = [0u8; 512];

        for _ in 0..4096 {
            let offset = ram[usize::from(line_ptr)];
            if offset == 0 {
                break;
            }
            if offset == 1 {
                line_ptr = line_ptr.wrapping_add(1);
                quad_step += 1;
                if quad_step >= 4 {
                    break;
                }
                cur_hsiz = init_hsiz;
                cur_vsiz = init_vsiz;
                tilt_acum = 0;
                (cur_x, cur_y, dx, dy, h_init, v_acum) = setup_quad(quad_step);
                continue;
            }

            let data_len = usize::from(offset) - 1;
            let data_start = line_ptr.wrapping_add(1);
            line_ptr = line_ptr.wrapping_add(u16::from(offset));

            // Advance vertical accumulator to determine how many screen rows this data line spans.
            v_acum += u32::from(cur_vsiz);
            let rows = v_acum >> 8;
            v_acum &= 0xFF;

            if rows == 0 {
                continue;
            }

            // Decode source pixels for this data line into `line_buf` only if at least one row
            // is vertically on screen.
            let any_row_visible = if dy > 0 {
                cur_y < SCREEN_HEIGHT as i32 && cur_y + (rows as i32) > 0
            } else {
                cur_y >= 0 && cur_y - (rows as i32) + 1 < SCREEN_HEIGHT as i32
            };
            let pixel_count = if any_row_visible {
                if literal_mode {
                    decode_literal_line(ram, data_start, data_len, bpp, &mut line_buf)
                } else {
                    decode_packed_line(ram, data_start, data_len, bpp, &mut line_buf)
                }
            } else {
                0
            };

            let vstretch = self.vstretch_enabled();
            let transparent_zero = spr_type >= 2;
            let fast_video_only = !collide_enabled && matches!(spr_type, 0 | 1 | 4 | 5 | 7);
            for _ in 0..rows {
                if cur_y >= 0 && cur_y < SCREEN_HEIGHT as i32 {
                    let y = cur_y as usize;
                    let row_vid = self.vidbas.wrapping_add((y * 80) as u16);
                    let row_coll = self.collbas.wrapping_add((y * 80) as u16);
                    let vid_flat = usize::from(row_vid) <= 0x10000 - 80;
                    let coll_flat = usize::from(row_coll) <= 0x10000 - 80;
                    let disjoint_vid_coll = row_vid.wrapping_sub(row_coll) >= 80
                        && row_coll.wrapping_sub(row_vid) >= 80;

                    // 1:1 unscaled horizontal fast path (`cur_hsiz == 0x0100`, `h_init < 0x0100`):
                    // every source pixel maps to exactly 1 screen pixel, so clip the source row
                    // once and eliminate per-pixel accumulator math and screen bounds checks.
                    let handled_unscaled = if cur_hsiz == 0x0100
                        && h_init < 0x0100
                        && pixel_count > 0
                        && vid_flat
                        && (fast_video_only
                            || (spr_type == 4 && collide_enabled && coll_flat && disjoint_vid_coll))
                    {
                        let (lo, hi) = if dx > 0 {
                            ((-cur_x).max(0), (SCREEN_WIDTH as i32 - cur_x).min(pixel_count as i32))
                        } else {
                            (
                                (cur_x - (SCREEN_WIDTH as i32 - 1)).max(0),
                                (cur_x + 1).min(pixel_count as i32),
                            )
                        };
                        if lo < hi {
                            let vis_src = &line_buf[lo as usize..hi as usize];
                            pixels_drawn += vis_src.len() as u32;
                            let v_base = usize::from(row_vid);
                            if fast_video_only {
                                let vrow = &mut ram[v_base..v_base + 80];
                                if dx > 0 {
                                    let mut ux = (cur_x + lo) as usize;
                                    if !transparent_zero {
                                        ever_on = true;
                                        let mut rem = vis_src;
                                        if ux & 1 != 0 {
                                            let pen = self.pen_index[usize::from(rem[0] & 0x0F)];
                                            let b = ux >> 1;
                                            vrow[b] = (vrow[b] & 0xF0) | (pen & 0x0F);
                                            ux += 1;
                                            rem = &rem[1..];
                                        }
                                        let (pairs, tail) = rem.as_chunks::<2>();
                                        let mut b = ux >> 1;
                                        for pair in pairs {
                                            let p0 = self.pen_index[usize::from(pair[0] & 0x0F)];
                                            let p1 = self.pen_index[usize::from(pair[1] & 0x0F)];
                                            vrow[b] = (p0 << 4) | (p1 & 0x0F);
                                            b += 1;
                                        }
                                        if let Some(&last) = tail.first() {
                                            let pen = self.pen_index[usize::from(last & 0x0F)];
                                            vrow[b] = (vrow[b] & 0x0F) | (pen << 4);
                                        }
                                    } else {
                                        for &raw_px in vis_src {
                                            let pen = self.pen_index[usize::from(raw_px & 0x0F)];
                                            if pen != 0 {
                                                let b = ux >> 1;
                                                vrow[b] = if ux & 1 == 0 {
                                                    (vrow[b] & 0x0F) | (pen << 4)
                                                } else {
                                                    (vrow[b] & 0xF0) | (pen & 0x0F)
                                                };
                                                ever_on = true;
                                            }
                                            ux += 1;
                                        }
                                    }
                                } else {
                                    let mut ux = (cur_x - lo) as usize;
                                    for &raw_px in vis_src {
                                        let pen = self.pen_index[usize::from(raw_px & 0x0F)];
                                        if !transparent_zero || pen != 0 {
                                            let b = ux >> 1;
                                            vrow[b] = if ux & 1 == 0 {
                                                (vrow[b] & 0x0F) | (pen << 4)
                                            } else {
                                                (vrow[b] & 0xF0) | (pen & 0x0F)
                                            };
                                            ever_on = true;
                                        }
                                        ux = ux.wrapping_sub(1);
                                    }
                                }
                            } else {
                                // `spr_type == 4 && collide_enabled` (NORMAL with disjoint flat buffers)
                                let c_base = usize::from(row_coll);
                                let mut ux = if dx > 0 {
                                    (cur_x + lo) as usize
                                } else {
                                    (cur_x - lo) as usize
                                };
                                for &raw_px in vis_src {
                                    let pen = self.pen_index[usize::from(raw_px & 0x0F)];
                                    if pen != 0 {
                                        let b = ux >> 1;
                                        if ux & 1 == 0 {
                                            ram[v_base + b] = (ram[v_base + b] & 0x0F) | (pen << 4);
                                            let old_c = ram[c_base + b];
                                            let existing = old_c >> 4;
                                            if existing > fred {
                                                fred = existing;
                                            }
                                            ram[c_base + b] = (old_c & 0x0F) | (coll_id << 4);
                                        } else {
                                            ram[v_base + b] =
                                                (ram[v_base + b] & 0xF0) | (pen & 0x0F);
                                            let old_c = ram[c_base + b];
                                            let existing = old_c & 0x0F;
                                            if existing > fred {
                                                fred = existing;
                                            }
                                            ram[c_base + b] = (old_c & 0xF0) | (coll_id & 0x0F);
                                        }
                                        ever_on = true;
                                    }
                                    ux = if dx > 0 { ux + 1 } else { ux.wrapping_sub(1) };
                                }
                            }
                        }
                        true
                    } else {
                        false
                    };

                    if !handled_unscaled {
                        let mut x = cur_x;
                        let mut h_acc = h_init;
                        let hsiz_u32 = u32::from(cur_hsiz);
                        for &raw_px in &line_buf[..pixel_count] {
                            if (dx > 0 && x >= SCREEN_WIDTH as i32) || (dx < 0 && x < 0) {
                                break;
                            }
                            h_acc += hsiz_u32;
                            let span = h_acc >> 8;
                            h_acc &= 0xFF;
                            if span == 0 {
                                continue;
                            }
                            let s = span as i32;
                            let (lo, hi) = if dx > 0 { (x, x + s - 1) } else { (x - s + 1, x) };
                            let x_start = x;
                            x += dx * s;
                            if lo >= SCREEN_WIDTH as i32 || hi < 0 {
                                continue;
                            }
                            let vis_start = lo.max(0) as usize;
                            let vis_end = (hi.min(SCREEN_WIDTH as i32 - 1) + 1) as usize;
                            let vis_len = (vis_end - vis_start) as u32;
                            let pen = self.pen_index[usize::from(raw_px & 0x0F)];
                            if pen == 0 && transparent_zero {
                                pixels_drawn += vis_len;
                                continue;
                            }
                            if fast_video_only && vid_flat {
                                let v_base = usize::from(row_vid);
                                fill_video_span(
                                    &mut ram[v_base..v_base + 80],
                                    vis_start,
                                    vis_end,
                                    pen,
                                );
                                ever_on = true;
                                pixels_drawn += vis_len;
                            } else if spr_type == 0
                                && collide_enabled
                                && vid_flat
                                && coll_flat
                                && disjoint_vid_coll
                            {
                                // BACKGROUND with collision enabled: writes video and collision
                                // directly without reading `fred`.
                                let v_base = usize::from(row_vid);
                                let c_base = usize::from(row_coll);
                                fill_video_span(
                                    &mut ram[v_base..v_base + 80],
                                    vis_start,
                                    vis_end,
                                    pen,
                                );
                                fill_video_span(
                                    &mut ram[c_base..c_base + 80],
                                    vis_start,
                                    vis_end,
                                    coll_id,
                                );
                                ever_on = true;
                                pixels_drawn += vis_len;
                            } else if spr_type == 4
                                && collide_enabled
                                && vid_flat
                                && coll_flat
                                && disjoint_vid_coll
                            {
                                // Common NORMAL sprite with collision enabled (`pen != 0` here).
                                fill_normal_collide_span(
                                    ram,
                                    usize::from(row_vid),
                                    usize::from(row_coll),
                                    vis_start,
                                    vis_end,
                                    pen,
                                    coll_id,
                                    &mut fred,
                                );
                                ever_on = true;
                                pixels_drawn += vis_len;
                            } else if fast_video_only {
                                for ux in vis_start..vis_end {
                                    let vaddr = usize::from(row_vid.wrapping_add((ux >> 1) as u16));
                                    let old = ram[vaddr];
                                    ram[vaddr] = if (ux & 1) == 0 {
                                        (old & 0x0F) | (pen << 4)
                                    } else {
                                        (old & 0xF0) | (pen & 0x0F)
                                    };
                                }
                                ever_on = true;
                                pixels_drawn += vis_len;
                            } else {
                                let mut px = x_start;
                                for _ in 0..span {
                                    if (0..SCREEN_WIDTH as i32).contains(&px) {
                                        if self.plot_pixel(
                                            ram,
                                            px as usize,
                                            y,
                                            pen,
                                            spr_type,
                                            collide_enabled,
                                            coll_id,
                                            &mut fred,
                                        ) {
                                            ever_on = true;
                                        }
                                        pixels_drawn += 1;
                                    }
                                    px += dx;
                                }
                            }
                        }
                    }
                }

                // Step to next screen row and apply stretch/tilt.
                cur_y += dy;
                cur_hsiz = (i32::from(cur_hsiz) + i32::from(self.stretch)).clamp(0, 0xFFFF) as u16;
                if vstretch {
                    cur_vsiz =
                        (i32::from(cur_vsiz) + i32::from(self.stretch)).clamp(0, 0xFFFF) as u16;
                }
                tilt_acum += i32::from(self.tilt);
                cur_x += tilt_acum >> 8;
                tilt_acum &= 0xFF;
            }
        }

        // Write collision depository byte (and EVER_ON bit 7 if requested).
        let is_colliding_type = matches!(spr_type, 0 | 2 | 3 | 4 | 6 | 7);
        if collide_enabled && is_colliding_type && self.colloff != 0xFFFF {
            let dep_addr = self.scbadr.wrapping_add(self.colloff);
            let val = if ever_on_enabled {
                (fred & 0x7F) | if ever_on { 0x00 } else { 0x80 }
            } else {
                fred
            };
            ram[usize::from(dep_addr)] = val;
        } else if ever_on_enabled && self.colloff != 0xFFFF {
            let dep_addr = self.scbadr.wrapping_add(self.colloff);
            let cur = ram[usize::from(dep_addr)];
            ram[usize::from(dep_addr)] = (cur & 0x7F) | if ever_on { 0x00 } else { 0x80 };
        }

        self.sprhsiz = cur_hsiz;
        self.sprvsiz = cur_vsiz;
        self.vsizacum = v_acum as u16;
        self.tiltacum = tilt_acum as u16;
        pixels_drawn
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn plot_pixel(
        &self,
        ram: &mut [u8; 0x10000],
        x: usize,
        y: usize,
        pen: u8,
        spr_type: u8,
        collide_enabled: bool,
        coll_id: u8,
        fred: &mut u8,
    ) -> bool {
        let mut draw_video = false;
        let mut xor_video = false;
        let mut do_collide = false;
        let mut write_only_coll = false;

        match spr_type {
            // 0: BACKGROUND (all pens including 0 draw video and write collision without reading)
            0 => {
                draw_video = true;
                write_only_coll = collide_enabled;
            }
            // 1: BACKNONCOLL (all pens including 0 draw video, no collision)
            1 => {
                draw_video = true;
            }
            // 2: BOUNDARY_SHADOW (0 transparent, 0xF collides without drawing video,
            // 0xE draws without colliding, 1..0xD draw & collide)
            2 => {
                if pen != 0 {
                    draw_video = pen != 0x0F;
                    do_collide = collide_enabled && pen != 0x0E;
                }
            }
            // 3: BOUNDARY (0 transparent, 0xF collides without drawing video, 1..0xE draw & collide)
            3 => {
                if pen != 0 {
                    draw_video = pen != 0x0F;
                    do_collide = collide_enabled && pen != 0x0E;
                }
            }
            // 4: NORMAL (0 transparent, 1..0xF draw & collide)
            4 => {
                if pen != 0 {
                    draw_video = true;
                    do_collide = collide_enabled;
                }
            }
            // 5: NONCOLL (0 transparent, 1..0xF draw video, no collision)
            5 => {
                if pen != 0 {
                    draw_video = true;
                }
            }
            // 6: XOR (0 transparent, XORs video, collides except 0xE)
            6 => {
                if pen != 0 {
                    xor_video = true;
                    do_collide = collide_enabled && pen != 0x0E;
                }
            }
            // 7: SHADOW (0 transparent, 0xE draws without colliding, others draw & collide)
            _ => {
                if pen != 0 {
                    draw_video = true;
                    do_collide = collide_enabled && pen != 0x0E;
                }
            }
        }

        if !draw_video && !xor_video && !do_collide && !write_only_coll {
            return false;
        }

        let byte_off = (y * 80 + (x >> 1)) as u16;
        let high_nibble = (x & 1) == 0;

        if draw_video || xor_video {
            let vaddr = usize::from(self.vidbas.wrapping_add(byte_off));
            let old = ram[vaddr];
            let next = if xor_video {
                if high_nibble { old ^ (pen << 4) } else { old ^ (pen & 0x0F) }
            } else if high_nibble {
                (old & 0x0F) | (pen << 4)
            } else {
                (old & 0xF0) | (pen & 0x0F)
            };
            ram[vaddr] = next;
        }

        if do_collide || write_only_coll {
            let caddr = usize::from(self.collbas.wrapping_add(byte_off));
            let old = ram[caddr];
            if do_collide {
                let existing = if high_nibble { old >> 4 } else { old & 0x0F };
                if existing > *fred {
                    *fred = existing;
                }
            }
            let next = if high_nibble {
                (old & 0x0F) | (coll_id << 4)
            } else {
                (old & 0xF0) | (coll_id & 0x0F)
            };
            ram[caddr] = next;
        }

        true
    }
}

/// Fills clipped pixel range `vis_start..vis_end` (`0 <= vis_start < vis_end <= 160`) in a
/// single 80-byte 4bpp scanline row with `pen`, using aligned byte-pair `slice::fill` for the
/// interior pairs.
#[inline(always)]
fn fill_video_span(vrow: &mut [u8], vis_start: usize, vis_end: usize, pen: u8) {
    let mut cur = vis_start;
    if cur & 1 != 0 {
        let b = cur >> 1;
        vrow[b] = (vrow[b] & 0xF0) | (pen & 0x0F);
        cur += 1;
    }
    let b_start = cur >> 1;
    let b_end = vis_end >> 1;
    if b_start < b_end {
        let pair = (pen << 4) | (pen & 0x0F);
        vrow[b_start..b_end].fill(pair);
    }
    if vis_end & 1 != 0 {
        let b = vis_end >> 1;
        vrow[b] = (vrow[b] & 0x0F) | (pen << 4);
    }
}

/// Fills clipped pixel range `vis_start..vis_end` for a colliding `NORMAL` sprite (`pen != 0`)
/// across disjoint, non-wrapping video and collision scanline rows, updating `fred` with the
/// maximum previously stored collision ID.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn fill_normal_collide_span(
    ram: &mut [u8; 0x10000],
    v_base: usize,
    c_base: usize,
    vis_start: usize,
    vis_end: usize,
    pen: u8,
    coll_id: u8,
    fred: &mut u8,
) {
    let mut cur = vis_start;
    let mut max_c = *fred;
    if cur & 1 != 0 {
        let b = cur >> 1;
        ram[v_base + b] = (ram[v_base + b] & 0xF0) | (pen & 0x0F);
        let old_c = ram[c_base + b];
        let existing = old_c & 0x0F;
        if existing > max_c {
            max_c = existing;
        }
        ram[c_base + b] = (old_c & 0xF0) | (coll_id & 0x0F);
        cur += 1;
    }
    let b_start = cur >> 1;
    let b_end = vis_end >> 1;
    if b_start < b_end {
        let pen_pair = (pen << 4) | (pen & 0x0F);
        let coll_pair = (coll_id << 4) | (coll_id & 0x0F);
        ram[v_base + b_start..v_base + b_end].fill(pen_pair);
        for slot in &mut ram[c_base + b_start..c_base + b_end] {
            let old_c = *slot;
            let hi = old_c >> 4;
            let lo = old_c & 0x0F;
            if hi > max_c {
                max_c = hi;
            }
            if lo > max_c {
                max_c = lo;
            }
            *slot = coll_pair;
        }
    }
    if vis_end & 1 != 0 {
        let b = vis_end >> 1;
        ram[v_base + b] = (ram[v_base + b] & 0x0F) | (pen << 4);
        let old_c = ram[c_base + b];
        let existing = old_c >> 4;
        if existing > max_c {
            max_c = existing;
        }
        ram[c_base + b] = (old_c & 0x0F) | (coll_id << 4);
    }
    *fred = max_c;
}

/// MSB-first bit reader over a sprite data line in RAM (buffered `u32` shifter).
struct BitReader<'a> {
    ram: &'a [u8; 0x10000],
    addr: u16,
    bytes_left: usize,
    buf: u32,
    bits_left: u8,
}

impl<'a> BitReader<'a> {
    #[inline]
    fn new(ram: &'a [u8; 0x10000], addr: u16, len: usize) -> Self {
        Self { ram, addr, bytes_left: len, buf: 0, bits_left: 0 }
    }

    #[inline(always)]
    fn remaining_bits(&self) -> usize {
        self.bytes_left * 8 + usize::from(self.bits_left)
    }

    #[inline(always)]
    fn read_bits(&mut self, count: u8) -> Option<u8> {
        while self.bits_left < count {
            if self.bytes_left == 0 {
                return None;
            }
            let b = self.ram[usize::from(self.addr)];
            self.addr = self.addr.wrapping_add(1);
            self.bytes_left -= 1;
            self.buf = (self.buf << 8) | u32::from(b);
            self.bits_left += 8;
        }
        self.bits_left -= count;
        Some(((self.buf >> self.bits_left) & ((1u32 << count) - 1)) as u8)
    }
}

fn decode_literal_line(
    ram: &[u8; 0x10000],
    start: u16,
    len: usize,
    bpp: u8,
    out: &mut [u8; 512],
) -> usize {
    // On Atari Lynx Suzy hardware, a literal scanline must leave at least one trailing bit
    // unused (if the last pixel touches bit 0 of the final byte, a trailing 0x00 byte is
    // appended). Therefore Suzy stops once `remaining_bits <= bpp`.
    let mut reader = BitReader::new(ram, start, len);
    let mut n = 0usize;
    let bpp_usize = usize::from(bpp);
    while n < out.len() && reader.remaining_bits() > bpp_usize {
        let Some(px) = reader.read_bits(bpp) else {
            break;
        };
        out[n] = px;
        n += 1;
    }
    n
}

fn decode_packed_line(
    ram: &[u8; 0x10000],
    start: u16,
    len: usize,
    bpp: u8,
    out: &mut [u8; 512],
) -> usize {
    let mut reader = BitReader::new(ram, start, len);
    let mut n = 0usize;
    while n < out.len() {
        let Some(hdr) = reader.read_bits(5) else {
            break;
        };
        if hdr == 0 {
            break; // 00000 = end of line
        }
        let literal = hdr & 0x10 != 0;
        let count = usize::from(hdr & 0x0F) + 1;
        if literal {
            for _ in 0..count {
                let Some(px) = reader.read_bits(bpp) else {
                    return n;
                };
                if n < out.len() {
                    out[n] = px;
                    n += 1;
                }
            }
        } else {
            let Some(px) = reader.read_bits(bpp) else {
                break;
            };
            let take = count.min(out.len() - n);
            out[n..n + take].fill(px);
            n += take;
        }
    }
    n
}

#[inline]
fn set_lo(word: u16, val: u8) -> u16 {
    (word & 0xFF00) | u16::from(val)
}

#[inline]
fn set_hi(word: u16, val: u8) -> u16 {
    (word & 0x00FF) | (u16::from(val) << 8)
}

#[inline]
fn read_ram_u8(ram: &[u8; 0x10000], ptr: &mut u16) -> u8 {
    let v = ram[usize::from(*ptr)];
    *ptr = ptr.wrapping_add(1);
    v
}

#[inline]
fn read_ram_u16(ram: &[u8; 0x10000], ptr: &mut u16) -> u16 {
    let lo = read_ram_u8(ram, ptr);
    let hi = read_ram_u8(ram, ptr);
    u16::from_le_bytes([lo, hi])
}

impl Stateful for Suzy {
    fn state(&mut self, io: &mut StateIo) {
        io.section(*b"SUZY", 1, |io, _| {
            self.tmpadr.state(io);
            self.tiltacum.state(io);
            let mut hoff = self.hoff as u16;
            hoff.state(io);
            self.hoff = hoff as i16;
            let mut voff = self.voff as u16;
            voff.state(io);
            self.voff = voff as i16;
            self.vidbas.state(io);
            self.collbas.state(io);
            self.vidadr.state(io);
            self.colladr.state(io);
            self.scbnext.state(io);
            self.sprdline.state(io);
            let mut hp = self.hposstrt as u16;
            hp.state(io);
            self.hposstrt = hp as i16;
            let mut vp = self.vposstrt as u16;
            vp.state(io);
            self.vposstrt = vp as i16;
            self.sprhsiz.state(io);
            self.sprvsiz.state(io);
            let mut st = self.stretch as u16;
            st.state(io);
            self.stretch = st as i16;
            let mut ti = self.tilt as u16;
            ti.state(io);
            self.tilt = ti as i16;
            self.sprdoff.state(io);
            self.sprvpos.state(io);
            self.colloff.state(io);
            self.vsizacum.state(io);
            self.hsizoff.state(io);
            self.vsizoff.state(io);
            self.scbadr.state(io);
            self.procadr.state(io);

            self.math_a.state(io);
            self.math_b.state(io);
            self.math_c.state(io);
            self.math_d.state(io);
            self.math_n.state(io);
            self.math_p.state(io);
            self.math_e.state(io);
            self.math_f.state(io);
            self.math_g.state(io);
            self.math_h.state(io);
            self.math_j.state(io);
            self.math_k.state(io);
            self.math_l.state(io);
            self.math_m.state(io);
            self.sign_ab.state(io);
            self.sign_cd.state(io);
            self.math_warning.state(io);
            self.math_carry.state(io);

            self.sprctl0.state(io);
            self.sprctl1.state(io);
            self.sprcoll.state(io);
            self.sprinit.state(io);
            self.suzybusen.state(io);
            self.sprgo.state(io);
            self.sprsys_write.state(io);
            self.unsafe_access.state(io);
            io.bytes(&mut self.pen_index);
            self.pending_ticks.state(io);
            self.scbs_drawn.state(io);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_video_span_and_collide_span_match_pixel_by_pixel_for_all_subranges() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = || -> u8 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 56) as u8
        };

        let mut base_ram = [0u8; 0x10000];
        for b in &mut base_ram[0x2000..0x2050] {
            *b = next();
        }
        for b in &mut base_ram[0x4000..0x4050] {
            *b = next();
        }

        // Test every edge alignment across a 20-pixel window plus full-row 0..160.
        let mut ranges: Vec<(usize, usize)> = Vec::new();
        for s in 0..20usize {
            for e in (s + 1)..=20usize {
                ranges.push((s, e));
            }
        }
        ranges.extend([(0, 160), (1, 160), (0, 159), (1, 159), (158, 160), (159, 160)]);

        for (vis_start, vis_end) in ranges {
            let pen = (next() & 0x0E) + 1;
            let coll_id = next() & 0x0F;
            let init_fred = next() & 0x07;

            let mut fast = base_ram;
            let mut ref_ram = base_ram;
            let mut fast_fred = init_fred;
            let mut ref_fred = init_fred;

            fill_video_span(&mut fast[0x2000..0x2050], vis_start, vis_end, pen);
            for ux in vis_start..vis_end {
                let b = 0x2000 + (ux >> 1);
                ref_ram[b] = if ux & 1 == 0 {
                    (ref_ram[b] & 0x0F) | (pen << 4)
                } else {
                    (ref_ram[b] & 0xF0) | (pen & 0x0F)
                };
            }
            assert_eq!(
                &fast[0x2000..0x2050],
                &ref_ram[0x2000..0x2050],
                "fill_video_span mismatch for {vis_start}..{vis_end}"
            );

            fast = base_ram;
            ref_ram = base_ram;
            fill_normal_collide_span(
                &mut fast,
                0x2000,
                0x4000,
                vis_start,
                vis_end,
                pen,
                coll_id,
                &mut fast_fred,
            );
            for ux in vis_start..vis_end {
                let vb = 0x2000 + (ux >> 1);
                let cb = 0x4000 + (ux >> 1);
                if ux & 1 == 0 {
                    ref_ram[vb] = (ref_ram[vb] & 0x0F) | (pen << 4);
                    ref_fred = ref_fred.max(ref_ram[cb] >> 4);
                    ref_ram[cb] = (ref_ram[cb] & 0x0F) | (coll_id << 4);
                } else {
                    ref_ram[vb] = (ref_ram[vb] & 0xF0) | (pen & 0x0F);
                    ref_fred = ref_fred.max(ref_ram[cb] & 0x0F);
                    ref_ram[cb] = (ref_ram[cb] & 0xF0) | (coll_id & 0x0F);
                }
            }
            assert_eq!(fast_fred, ref_fred, "fred mismatch for {vis_start}..{vis_end}");
            assert_eq!(
                &fast[0x2000..0x2050],
                &ref_ram[0x2000..0x2050],
                "collide video mismatch for {vis_start}..{vis_end}"
            );
            assert_eq!(
                &fast[0x4000..0x4050],
                &ref_ram[0x4000..0x4050],
                "collide buf mismatch for {vis_start}..{vis_end}"
            );
        }
    }

    #[test]
    fn suzy_unscaled_and_scaled_fast_paths_match_reference_plot_pixel() {
        let mut cart = Cartridge::load(&vec![0u8; 512]).unwrap();
        // Test combinations of sprite type, collide, hflip, hpos (clipped left/mid/right),
        // hsiz (1:1 unscaled, scaled down, scaled up), hsizoff (<256 and >=256), and
        // disjoint vs overlapping vidbas/collbas.
        let configs = [
            // (spr_type, collide, hflip, hpos, hsiz, hsizoff, vidbas, collbas)
            (0u8, false, false, -3i16, 0x0100u16, 0x007Fu16, 0x2000u16, 0x4000u16),
            (0u8, true, false, 0i16, 0xA000u16, 0x007Fu16, 0x2000u16, 0x4000u16),
            (4u8, false, false, 5i16, 0x0100u16, 0x007Fu16, 0x2000u16, 0x4000u16),
            (4u8, false, true, 162i16, 0x0100u16, 0x007Fu16, 0x2000u16, 0x4000u16),
            (4u8, true, false, 1i16, 0x0100u16, 0x007Fu16, 0x2000u16, 0x4000u16),
            (4u8, true, true, 12i16, 0x0100u16, 0x007Fu16, 0x2000u16, 0x4000u16),
            (4u8, true, false, -4i16, 0x0280u16, 0x007Fu16, 0x2000u16, 0x4000u16),
            (4u8, false, false, 3i16, 0x0100u16, 0x0180u16, 0x2000u16, 0x4000u16),
            (4u8, true, false, 4i16, 0x0100u16, 0x007Fu16, 0x2000u16, 0x2000u16), // overlapping
            (5u8, false, false, 0i16, 0x0100u16, 0x007Fu16, 0xFFD0u16, 0x4000u16), // wrapping vidbas
        ];

        for (idx, &(spr_type, collide, hflip, hpos, hsiz, hsizoff, vidbas, collbas)) in
            configs.iter().enumerate()
        {
            let mut ram_fast = [0u8; 0x10000];
            for (i, b) in ram_fast.iter_mut().enumerate() {
                *b = ((i * 7 + idx * 13) & 0x77) as u8;
            }
            // Literal 4bpp 6-pixel row: pens [0, 3, 7, 0, 12, 5] + trailing 0x00 pad byte
            let line_bytes: [u8; 5] = [0x05, 0x03, 0x70, 0xC5, 0x00];
            let data: [u8; 6] =
                [line_bytes[0], line_bytes[1], line_bytes[2], line_bytes[3], line_bytes[4], 0x00];
            ram_fast[0x0340..0x0340 + data.len()].copy_from_slice(&data);

            let sprctl0 = 0xC0 | (u8::from(hflip) << 5) | spr_type;
            let sprctl1 = 0x90; // LITERAL | REHV
            let sprcoll = if collide { 0x09 } else { 0x29 };
            let [hp_lo, hp_hi] = (hpos as u16).to_le_bytes();
            let [hs_lo, hs_hi] = hsiz.to_le_bytes();
            let scb: [u8; 23] = [
                sprctl0, sprctl1, sprcoll, 0x00, 0x00, 0x40, 0x03, hp_lo, hp_hi, 0x00, 0x00, hs_lo,
                hs_hi, 0x00, 0x01, 0x01, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF,
            ];
            ram_fast[0x0300..0x0300 + scb.len()].copy_from_slice(&scb);
            let mut ram_ref = ram_fast;

            let mut suzy = Suzy::new();
            suzy.vidbas = vidbas;
            suzy.collbas = collbas;
            suzy.colloff = 0x0020;
            suzy.hsizoff = hsizoff;
            suzy.scbnext = 0x0300;
            suzy.sprgo = 0x05; // GO | EVER_ON
            suzy.write(0xFC91, 0x05, &mut ram_fast, &mut cart);

            // Reference single-row render via `plot_pixel`.
            let mut ref_suzy = Suzy::new();
            ref_suzy.vidbas = vidbas;
            ref_suzy.collbas = collbas;
            ref_suzy.colloff = 0x0020;
            ref_suzy.hsizoff = hsizoff;
            ref_suzy.pen_index = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
            let mut line_buf = [0u8; 512];
            let px_count = decode_literal_line(&ram_ref, 0x0341, 4, 4, &mut line_buf);
            let dx = if hflip { -1i32 } else { 1i32 };
            let mut x = i32::from(hpos);
            let mut h_acc = u32::from(hsizoff);
            let mut fred = 0u8;
            let mut ever_on = false;
            let mut pixels_drawn = 0u32;
            for &raw_px in &line_buf[..px_count] {
                h_acc += u32::from(hsiz);
                let span = h_acc >> 8;
                h_acc &= 0xFF;
                let pen = ref_suzy.pen_index[usize::from(raw_px & 0x0F)];
                for _ in 0..span {
                    if (0..SCREEN_WIDTH as i32).contains(&x) {
                        if ref_suzy.plot_pixel(
                            &mut ram_ref,
                            x as usize,
                            0,
                            pen,
                            spr_type,
                            collide,
                            0x09,
                            &mut fred,
                        ) {
                            ever_on = true;
                        }
                        pixels_drawn += 1;
                    }
                    x += dx;
                }
            }
            let is_coll_type = matches!(spr_type, 0 | 2 | 3 | 4 | 6 | 7);
            if collide && is_coll_type {
                ram_ref[0x0320] = (fred & 0x7F) | if ever_on { 0x00 } else { 0x80 };
            } else {
                ram_ref[0x0320] = (ram_ref[0x0320] & 0x7F) | if ever_on { 0x00 } else { 0x80 };
            }

            assert_eq!(ram_fast, ram_ref, "RAM mismatch on config #{idx}");
            assert_eq!(
                suzy.pending_ticks,
                64 + pixels_drawn * 4,
                "ticks mismatch on config #{idx}"
            );
        }
    }
}
