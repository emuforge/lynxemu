//! Atari Lynx Microwire serial EEPROM (`93C46`, `93C66`, `93C86`).
//!
//! Written from Microchip's public 93C46/93C66/93C86 data sheets and Karri Kaksonen's `cc65`
//! Lynx EEPROM library documentation. Lynx cartridges most commonly wire a 16-bit-organized
//! `93C46` (128 bytes = 64 × 16-bit words) or larger `93C66`/`93C86` to `SYSCTL1` (`CS`),
//! `AUDIN` (`DI`/`DO`), and `RCART0` strobe (`CLK`).

use forge_state::{StateIo, Stateful};

/// Supported Microwire EEPROM variants used by Atari Lynx cartridges.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EepromKind {
    /// No EEPROM present.
    #[default]
    None,
    /// 93C46: 128 bytes (64 × 16-bit words, 6-bit address).
    E93c46,
    /// 93C56: 256 bytes (128 × 16-bit words, 8-bit address).
    E93c56,
    /// 93C66: 512 bytes (256 × 16-bit words, 8-bit address).
    E93c66,
    /// 93C76: 1024 bytes (512 × 16-bit words, 10-bit address).
    E93c76,
    /// 93C86: 2048 bytes (1024 × 16-bit words, 10-bit address).
    E93c86,
}

impl EepromKind {
    /// Storage capacity in bytes.
    #[must_use]
    pub const fn byte_len(self) -> usize {
        match self {
            Self::None => 0,
            Self::E93c46 => 128,
            Self::E93c56 => 256,
            Self::E93c66 => 512,
            Self::E93c76 => 1024,
            Self::E93c86 => 2048,
        }
    }

    /// Number of address bits in 16-bit organization (Microchip 93Cxx data sheets).
    #[must_use]
    pub const fn addr_bits(self) -> u8 {
        match self {
            Self::None => 0,
            Self::E93c46 => 6,
            Self::E93c56 | Self::E93c66 => 8,
            Self::E93c76 | Self::E93c86 => 10,
        }
    }

    /// Decodes the LNX header EEPROM field (bits 0..=2: type, bit 6: 8-bit mode).
    #[must_use]
    pub const fn from_lnx_byte(val: u8) -> (Self, bool) {
        let bit8 = val & 0x40 != 0;
        let kind = match val & 0x07 {
            1 => Self::E93c46,
            2 => Self::E93c56,
            3 => Self::E93c66,
            4 => Self::E93c76,
            5 => Self::E93c86,
            _ => Self::None,
        };
        (kind, bit8)
    }

    const fn tag(self) -> u8 {
        match self {
            Self::None => 0,
            Self::E93c46 => 1,
            Self::E93c56 => 2,
            Self::E93c66 => 3,
            Self::E93c76 => 4,
            Self::E93c86 => 5,
        }
    }

    const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            0 => Some(Self::None),
            1 => Some(Self::E93c46),
            2 => Some(Self::E93c56),
            3 => Some(Self::E93c66),
            4 => Some(Self::E93c76),
            5 => Some(Self::E93c86),
            _ => None,
        }
    }
}

const PHASE_IDLE: u8 = 0;
const PHASE_CMD: u8 = 1;
const PHASE_WRITE: u8 = 2;
const PHASE_READ: u8 = 3;
const PHASE_DONE: u8 = 4;

/// Microwire 93Cxx serial EEPROM state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Eeprom {
    kind: EepromKind,
    mode_8bit: bool,
    data: Vec<u8>,
    cs: bool,
    clk: bool,
    phase: u8,
    bits: u32,
    count: u8,
    opcode: u8,
    address: u16,
    read_word: u16,
    read_bits_left: u8,
    out: bool,
    writable: bool,
    dirty: bool,
}

impl Eeprom {
    /// Creates a blank (all `0xFF`) EEPROM of the given kind.
    #[must_use]
    pub fn new(kind: EepromKind, mode_8bit: bool) -> Self {
        Self {
            kind,
            mode_8bit,
            data: vec![0xFF; kind.byte_len()],
            cs: false,
            clk: false,
            phase: PHASE_IDLE,
            bits: 0,
            count: 0,
            opcode: 0,
            address: 0,
            read_word: 0,
            read_bits_left: 0,
            out: true,
            writable: false,
            dirty: false,
        }
    }

    /// Whether an EEPROM chip is fitted on this cartridge.
    #[must_use]
    pub const fn present(&self) -> bool {
        !matches!(self.kind, EepromKind::None)
    }

    /// Raw EEPROM bytes for persistent save files.
    #[must_use]
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// Loads previously saved EEPROM bytes.
    pub fn load_data(&mut self, saved: &[u8]) {
        if !self.present() || saved.is_empty() {
            return;
        }
        let n = saved.len().min(self.data.len());
        self.data[..n].copy_from_slice(&saved[..n]);
    }

    /// Whether EEPROM contents have been written since creation or last check.
    #[must_use]
    pub const fn dirty(&self) -> bool {
        self.dirty
    }

    /// Clears the dirty flag after flushing saves to disk.
    pub fn clear_dirty(&mut self) {
        self.dirty = false;
    }

    /// Drives CS, CLK, and DI lines.
    pub fn update(&mut self, cs: bool, clk: bool, di: bool) {
        if !self.present() {
            return;
        }
        let rising = clk && !self.clk;
        self.clk = clk;
        if !cs {
            self.cs = false;
            self.phase = PHASE_IDLE;
            self.out = true;
            return;
        }
        self.cs = true;
        if rising {
            self.clock_bit(di);
        }
    }

    /// Reads the DO output pin (high when ready or high-Z).
    #[must_use]
    pub const fn output(&self) -> bool {
        self.out
    }

    fn word_bits(&self) -> u8 {
        if self.mode_8bit { 8 } else { 16 }
    }

    fn addr_bits(&self) -> u8 {
        let base = self.kind.addr_bits();
        if self.mode_8bit { base + 1 } else { base }
    }

    fn clock_bit(&mut self, di: bool) {
        match self.phase {
            PHASE_IDLE => {
                if di {
                    self.phase = PHASE_CMD;
                    self.bits = 0;
                    self.count = 0;
                }
            }
            PHASE_CMD => {
                self.bits = (self.bits << 1) | u32::from(di);
                self.count += 1;
                if self.count == 2 + self.addr_bits() {
                    self.dispatch_command();
                }
            }
            PHASE_WRITE => {
                self.bits = (self.bits << 1) | u32::from(di);
                self.count += 1;
                if self.count == self.word_bits() {
                    if self.writable {
                        if self.opcode == 1 {
                            self.write_cell(self.address, self.bits as u16);
                        } else {
                            let count = self.cell_count();
                            for idx in 0..count {
                                self.write_cell(idx, self.bits as u16);
                            }
                        }
                        self.dirty = true;
                    }
                    self.phase = PHASE_DONE;
                    self.out = true;
                }
            }
            PHASE_READ => {
                if self.read_bits_left == 0 {
                    self.read_word = self.read_cell(self.address);
                    self.read_bits_left = self.word_bits();
                    self.address = (self.address + 1) % self.cell_count();
                }
                self.read_bits_left -= 1;
                self.out = ((self.read_word >> self.read_bits_left) & 1) != 0;
            }
            _ => {}
        }
    }

    fn cell_count(&self) -> u16 {
        let bytes = self.data.len();
        if self.mode_8bit { bytes as u16 } else { (bytes / 2) as u16 }
    }

    fn read_cell(&self, addr: u16) -> u16 {
        let count = self.cell_count().max(1);
        let idx = usize::from(addr % count);
        if self.mode_8bit {
            u16::from(self.data[idx])
        } else {
            u16::from_le_bytes([self.data[idx * 2], self.data[idx * 2 + 1]])
        }
    }

    fn write_cell(&mut self, addr: u16, value: u16) {
        let count = self.cell_count().max(1);
        let idx = usize::from(addr % count);
        if self.mode_8bit {
            self.data[idx] = value as u8;
        } else {
            let [lo, hi] = value.to_le_bytes();
            self.data[idx * 2] = lo;
            self.data[idx * 2 + 1] = hi;
        }
    }

    fn dispatch_command(&mut self) {
        let abits = self.addr_bits();
        let mask = (1u32 << abits) - 1;
        let op = ((self.bits >> abits) & 0x03) as u8;
        let addr = (self.bits & mask) as u16;
        self.opcode = op;
        self.address = addr;
        match op {
            // READ: outputs dummy 0 bit first, then MSB..LSB of cell.
            2 => {
                self.phase = PHASE_READ;
                self.read_word = self.read_cell(addr);
                self.read_bits_left = self.word_bits();
                self.address = (addr + 1) % self.cell_count().max(1);
                self.out = false;
            }
            // WRITE
            1 => {
                self.phase = PHASE_WRITE;
                self.bits = 0;
                self.count = 0;
            }
            // ERASE
            3 => {
                if self.writable {
                    self.write_cell(addr, 0xFFFF);
                    self.dirty = true;
                }
                self.phase = PHASE_DONE;
                self.out = true;
            }
            // Extended commands (00): top 2 address bits select EWDS/WRAL/ERAL/EWEN.
            _ => match (addr >> (abits - 2)) & 0x03 {
                0 => {
                    self.writable = false;
                    self.phase = PHASE_DONE;
                }
                1 => {
                    self.phase = PHASE_WRITE;
                    self.bits = 0;
                    self.count = 0;
                }
                2 => {
                    if self.writable {
                        self.data.fill(0xFF);
                        self.dirty = true;
                    }
                    self.phase = PHASE_DONE;
                    self.out = true;
                }
                _ => {
                    self.writable = true;
                    self.phase = PHASE_DONE;
                }
            },
        }
    }
}

impl Stateful for Eeprom {
    fn state(&mut self, io: &mut StateIo) {
        io.section(*b"EEPR", 1, |io, _| {
            let mut tag = self.kind.tag();
            tag.state(io);
            self.mode_8bit.state(io);
            if io.loading() {
                if let Some(k) = EepromKind::from_tag(tag) {
                    self.kind = k;
                    self.data.resize(k.byte_len(), 0xFF);
                } else {
                    io.fail("unknown Lynx EEPROM type");
                    return;
                }
            }
            io.bytes(&mut self.data);
            self.cs.state(io);
            self.clk.state(io);
            self.phase.state(io);
            self.bits.state(io);
            self.count.state(io);
            self.opcode.state(io);
            self.address.state(io);
            self.read_word.state(io);
            self.read_bits_left.state(io);
            self.out.state(io);
            self.writable.state(io);
        });
    }
}
