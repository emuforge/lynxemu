//! Atari Lynx cartridge loader (`.lnx`, `.lyx`, `.o` / BLL) and shift-register bus.
//!
//! Written from public Atari Lynx cartridge specifications (Handy LNX 64-byte header format,
//! Karri Kaksonen's `cc65` Lynx bootloader documentation, and 42Bastian's BLL `.o` header).

use std::fmt;

use forge_state::{StateIo, Stateful};

use crate::eeprom::{Eeprom, EepromKind};

/// Preferred physical screen rotation declared by a cartridge header.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rotation {
    /// Standard horizontal landscape (160×102).
    #[default]
    None,
    /// Rotated 90° counter-clockwise (vertical portrait, left-hand top).
    Left,
    /// Rotated 90° clockwise (vertical portrait, right-hand top).
    Right,
    /// Rotated 180° (upside-down horizontal landscape, 160x102).
    Flipped,
}

/// Cartridge format that was loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// `.lnx` container with 64-byte Handy header.
    Lnx,
    /// `.lyx` headerless raw cartridge dump.
    Lyx,
    /// `.o` / `BS93` BLL homebrew RAM executable.
    HomebrewO,
}

/// Error returned when a ROM image cannot be loaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CartError {
    /// The input image is empty or too short for its header.
    TooShort,
    /// The LNX header has invalid parameters (e.g. zero bank0 page size).
    InvalidHeader(&'static str),
}

impl fmt::Display for CartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort => write!(f, "Atari Lynx ROM image is too short"),
            Self::InvalidHeader(msg) => write!(f, "invalid Atari Lynx ROM header: {msg}"),
        }
    }
}

impl std::error::Error for CartError {}

/// Parsed BLL `.o` homebrew executable payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomebrewImage {
    /// RAM address where the executable is loaded and entered.
    pub load_addr: u16,
    /// Raw executable bytes.
    pub data: Vec<u8>,
}

/// Cartridge state, ROM banks, shift-register addressing, and optional EEPROM.
#[derive(Clone, Debug)]
pub struct Cartridge {
    /// Detected file format.
    pub format: Format,
    /// Cartridge title from the LNX header (if present).
    pub title: String,
    /// Manufacturer string from the LNX header (if present).
    pub manufacturer: String,
    /// Preferred screen orientation from the LNX header.
    pub rotation: Rotation,
    /// Optional BLL `.o` executable image (loads directly to RAM).
    pub homebrew: Option<HomebrewImage>,
    /// Bank 0 ROM data.
    bank0: Vec<u8>,
    /// Bank 1 ROM data (optional).
    bank1: Vec<u8>,
    /// Bytes per block in bank 0 (power of two, typically 512, 1024, or 2048).
    page_size0: usize,
    /// Bytes per block in bank 1 (0 if unused).
    page_size1: usize,
    /// Whether `AUDIN` (Mikey `IODAT` bit 4) acts as an upper bank address line.
    use_audin: bool,
    /// 8-bit cartridge block address shift register (clocked by `SYSCTL1` bit 0).
    shift_reg: u8,
    /// Intra-block byte ripple counter (incremented on `RCART0`/`RCART1` reads).
    counter: u16,
    /// Previous `SYSCTL1` bit 0 strobe level for rising-edge detection.
    strobe: bool,
    /// Current `AUDIN` output bit driven by Mikey (`IODAT` bit 4).
    audin: bool,
    /// Optional serial Microwire EEPROM.
    pub eeprom: Eeprom,
}

impl Cartridge {
    /// Parses a `.lnx`, `.lyx`, or `.o` (BLL) image.
    pub fn load(raw: &[u8]) -> Result<Self, CartError> {
        if raw.len() < 10 {
            return Err(CartError::TooShort);
        }

        // 1. Check for LNX 64-byte header ("LYNX").
        if raw.len() > 64 && &raw[0..4] == b"LYNX" {
            return Self::load_lnx(raw);
        }

        // 2. Check for BLL `.o` executable (`0x80 0x08` + load_addr BE + len BE + "BS93").
        if raw.len() >= 10 && raw[0] == 0x80 && raw[1] == 0x08 && &raw[6..10] == b"BS93" {
            let load_addr = u16::from_be_bytes([raw[2], raw[3]]);
            let data = raw[10..].to_vec();
            return Ok(Self {
                format: Format::HomebrewO,
                title: String::new(),
                manufacturer: String::new(),
                rotation: Rotation::None,
                homebrew: Some(HomebrewImage { load_addr, data }),
                bank0: Vec::new(),
                bank1: Vec::new(),
                page_size0: 0,
                page_size1: 0,
                use_audin: false,
                shift_reg: 0,
                counter: 0,
                strobe: false,
                audin: false,
                eeprom: Eeprom::new(EepromKind::None, false),
            });
        }

        // 3. Raw `.lyx` headerless cartridge image.
        Self::load_lyx(raw)
    }

    fn load_lnx(raw: &[u8]) -> Result<Self, CartError> {
        let mut page_size0 = usize::from(u16::from_le_bytes([raw[4], raw[5]]));
        let page_size1 = usize::from(u16::from_le_bytes([raw[6], raw[7]]));
        let payload = &raw[64..];
        if payload.is_empty() {
            return Err(CartError::TooShort);
        }

        let title = trim_ascii(&raw[10..42]);
        let manufacturer = trim_ascii(&raw[42..58]);
        let rotation = match raw[58] {
            1 => Rotation::Left,
            2 => Rotation::Right,
            _ => Rotation::None,
        };
        let aud_bits = raw[59];
        let (eeprom_kind, eeprom_8bit) = EepromKind::from_lnx_byte(raw[60]);

        // Some dumps leave page_size0 = 0; infer from payload size as for .lyx.
        if page_size0 == 0 {
            page_size0 = infer_page_size(payload.len());
        }
        if !page_size0.is_power_of_two() || page_size0 > 4096 {
            return Err(CartError::InvalidHeader("bank0 page size must be a power of two <= 4096"));
        }

        let bank0_std = page_size0 * 256;
        let use_audin = aud_bits != 0 || (page_size1 == 0 && payload.len() > bank0_std);
        let bank0_len = if use_audin { bank0_std * 2 } else { bank0_std };

        let mut bank0 = vec![0xFFu8; bank0_len];
        let copy0 = payload.len().min(bank0_len);
        bank0[..copy0].copy_from_slice(&payload[..copy0]);
        if copy0 > 0 && copy0 < bank0_len && copy0.is_power_of_two() {
            for off in (copy0..bank0_len).step_by(copy0) {
                bank0[off..off + copy0].copy_from_slice(&payload[..copy0]);
            }
        }

        let bank1 = if page_size1 > 0 && payload.len() > bank0_len {
            let mut b1 = vec![0xFFu8; page_size1 * 256];
            let rem = &payload[bank0_len..];
            let copy1 = rem.len().min(b1.len());
            b1[..copy1].copy_from_slice(&rem[..copy1]);
            b1
        } else {
            Vec::new()
        };

        Ok(Self {
            format: Format::Lnx,
            title,
            manufacturer,
            rotation,
            homebrew: None,
            bank0,
            bank1,
            page_size0,
            page_size1,
            use_audin,
            shift_reg: 0,
            counter: 0,
            strobe: false,
            audin: false,
            eeprom: Eeprom::new(eeprom_kind, eeprom_8bit),
        })
    }

    fn load_lyx(raw: &[u8]) -> Result<Self, CartError> {
        let page_size0 = infer_page_size(raw.len());
        let bank0_std = page_size0 * 256;
        let use_audin = raw.len() > bank0_std;
        let bank0_len = if use_audin { bank0_std * 2 } else { bank0_std };

        let mut bank0 = vec![0xFFu8; bank0_len];
        let copy0 = raw.len().min(bank0_len);
        bank0[..copy0].copy_from_slice(&raw[..copy0]);

        Ok(Self {
            format: Format::Lyx,
            title: String::new(),
            manufacturer: String::new(),
            rotation: Rotation::None,
            homebrew: None,
            bank0,
            bank1: Vec::new(),
            page_size0,
            page_size1: 0,
            use_audin,
            shift_reg: 0,
            counter: 0,
            strobe: false,
            audin: false,
            eeprom: Eeprom::new(EepromKind::None, false),
        })
    }

    /// Resets cartridge shift register and counter to power-on state (block 0, offset 0).
    pub fn reset(&mut self) {
        self.shift_reg = 0;
        self.counter = 0;
        self.strobe = false;
        self.audin = false;
    }

    /// Directly selects cartridge block `block` and resets the intra-block counter to 0
    /// (used by the HLE `$FE00` boot ROM block-select routine).
    pub fn select_block(&mut self, block: u8) {
        self.shift_reg = block;
        self.counter = 0;
        self.strobe = false;
    }

    /// Updates `AUDIN` bank select line (Mikey `IODAT` bit 4).
    pub fn set_audin(&mut self, high: bool) {
        self.audin = high;
    }

    /// Clocks the cartridge address shift register from `SYSCTL1` bit 0 (`strobe`) and
    /// `IODAT` bit 1 (`data`).
    ///
    /// On Atari Lynx hardware (as exercised by `cc65`'s `seclynxblock`), a rising edge on
    /// `CART_ADDR_STROBE` shifts `CART_ADDR_DATA` into the 8-bit block register and resets
    /// the intra-block byte counter to zero.
    pub fn write_strobe(&mut self, strobe: bool, data: bool) {
        if strobe && !self.strobe {
            self.shift_reg = (self.shift_reg << 1) | u8::from(data);
            self.counter = 0;
        }
        if strobe {
            self.counter = 0;
        }
        self.strobe = strobe;
    }

    /// Reads the next byte from `BANK0` (`RCART0` `$FCB2`) and advances the ripple counter.
    pub fn read_bank0(&mut self) -> u8 {
        if self.page_size0 == 0 || self.bank0.is_empty() {
            return 0xFF;
        }
        let block =
            usize::from(self.shift_reg) | if self.use_audin && self.audin { 0x100 } else { 0 };
        let addr = block * self.page_size0 + usize::from(self.counter);
        let val = self.bank0.get(addr).copied().unwrap_or(0xFF);
        self.advance_counter();
        val
    }

    /// Reads the next byte from `BANK1` (`RCART1` `$FCB3`) and advances the ripple counter.
    pub fn read_bank1(&mut self) -> u8 {
        if self.page_size1 == 0 || self.bank1.is_empty() {
            self.advance_counter();
            return 0xFF;
        }
        let offset = usize::from(self.counter) & (self.page_size1 - 1);
        let addr = usize::from(self.shift_reg) * self.page_size1 + offset;
        let val = self.bank1.get(addr).copied().unwrap_or(0xFF);
        self.advance_counter();
        val
    }

    /// Writes to `BANK0` / `BANK1` (clocks the ripple counter and EEPROM if present).
    pub fn write_cart(&mut self, _value: u8) {
        self.advance_counter();
    }

    /// Peeks a byte from `BANK0` at `(block, offset)` without advancing the hardware counter.
    #[must_use]
    pub fn peek_bank0(&self, block: usize, offset: usize) -> u8 {
        if self.page_size0 == 0 {
            return 0xFF;
        }
        let addr = block * self.page_size0 + (offset & (self.page_size0 - 1));
        self.bank0.get(addr).copied().unwrap_or(0xFF)
    }

    /// Bank 0 raw bytes (for hashing / lab identification).
    #[must_use]
    pub fn bank0_bytes(&self) -> &[u8] {
        &self.bank0
    }

    /// Bank 0 block size in bytes.
    #[must_use]
    pub const fn page_size0(&self) -> usize {
        self.page_size0
    }

    /// Current shift register (block number) and intra-block offset (for diagnostics).
    #[must_use]
    pub const fn position(&self) -> (u8, u16) {
        (self.shift_reg, self.counter)
    }

    fn advance_counter(&mut self) {
        if !self.strobe {
            self.counter = (self.counter.wrapping_add(1)) & 0x07FF;
        }
    }
}

impl Stateful for Cartridge {
    fn state(&mut self, io: &mut StateIo) {
        io.section(*b"CART", 1, |io, _| {
            self.shift_reg.state(io);
            self.counter.state(io);
            self.strobe.state(io);
            self.audin.state(io);
            self.eeprom.state(io);
        });
    }
}

fn infer_page_size(len: usize) -> usize {
    if len <= 128 * 1024 {
        512
    } else if len <= 256 * 1024 {
        1024
    } else {
        2048
    }
}

fn trim_ascii(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim().to_owned()
}
