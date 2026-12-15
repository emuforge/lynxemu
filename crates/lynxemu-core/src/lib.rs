//! Atari Lynx emulator core library (`lynxemu-core`).
//!
//! Written from scratch in Rust from public Atari Lynx hardware documentation and tests, with
//! no window, sound device, gamepad, or file I/O of its own.
#![forbid(unsafe_code)]

pub mod boot;
pub mod cart;
pub mod eeprom;
pub mod input;
pub mod lab;
pub mod mikey;
pub mod suzy;

use forge_6502::{Bus, Cpu, Variant};
use forge_state::{StateIo, Stateful};

pub use crate::boot::BootResult;
pub use crate::cart::{CartError, Cartridge, Format, Rotation};
pub use crate::input::Input;
pub use crate::mikey::{AUDIO_RATE_HZ, MASTER_CLOCK_HZ, Mikey, SCREEN_HEIGHT, SCREEN_WIDTH};
pub use crate::suzy::Suzy;

/// Nominal Atari Lynx frame rate (60 Hz standard LCD timing: 16 MHz / (159 us * 105 lines)).
pub const FRAME_RATE_HZ: f64 = 16_000_000.0 / (16.0 * 159.0 * 105.0);

/// Maximum 16 MHz master ticks per `run_frame` call (~2 frames at 60 Hz) as a safety guard
/// in case a game temporarily stops Timer 0 or Timer 2.
const MAX_FRAME_TICKS: u64 = 550_000;

/// Complete Atari Lynx console state.
#[derive(Clone, Debug)]
pub struct Lynx {
    /// 65SC02 processor (inside Mikey).
    pub cpu: Cpu,
    /// 64 KiB shared RAM (`$0000–$FFFF`).
    pub ram: [u8; 0x10000],
    /// Mikey ASIC (timers, audio, LCD, interrupts, I/O, UART).
    pub mikey: Mikey,
    /// Suzy ASIC (math engine, sprite blitter, inputs, cart bus).
    pub suzy: Suzy,
    /// Inserted cartridge (ROM banks + optional EEPROM).
    pub cart: Cartridge,
    /// Result of the HLE stage-0 boot loader.
    pub boot_result: BootResult,
    /// Count of unexpected reads from `$FE00–$FFF7` while boot ROM is mapped (diagnostics).
    pub rom_access_count: u64,
    /// Total 16 MHz master ticks elapsed since boot.
    pub master_ticks: u64,
}

impl Lynx {
    /// Loads a `.lnx`, `.lyx`, or `.o` (BLL) image and runs the HLE boot sequence.
    pub fn load(rom: &[u8]) -> Result<Self, CartError> {
        let cart = Cartridge::load(rom)?;
        let mut lynx = Self {
            cpu: Cpu::new(Variant::Cmos65sc02),
            ram: [0u8; 0x10000],
            mikey: Mikey::new(),
            suzy: Suzy::new(),
            cart,
            boot_result: BootResult { entry_pc: 0x0200, loaded_bytes: 0, verified: false },
            rom_access_count: 0,
            master_ticks: 0,
        };
        lynx.reset();
        Ok(lynx)
    }

    /// Resets the Atari Lynx and runs the HLE stage-0 cartridge loader into RAM.
    pub fn reset(&mut self) {
        self.ram.fill(0);
        self.mikey.reset_post_boot();
        self.suzy.reset();
        self.boot_result = boot::boot_cartridge(&mut self.cart, &mut self.ram);
        self.rom_access_count = 0;
        self.master_ticks = 0;

        // Place 65SC02 directly at stage-0 entry PC with post-reset registers (bypassing the
        // 7-cycle reset vector fetch since HLE boot already ran).
        self.cpu = Cpu::new(Variant::Cmos65sc02);
        // Run one dummy reset step using a tiny inline vector pointing to entry_pc.
        let [lo, hi] = self.boot_result.entry_pc.to_le_bytes();
        let mut reset_bus = ResetBus { lo, hi };
        self.cpu.step(&mut reset_bus);
        self.cpu.s = 0xFF;
    }

    /// Native display width (160).
    #[must_use]
    pub const fn width(&self) -> usize {
        SCREEN_WIDTH
    }

    /// Native display height (102).
    #[must_use]
    pub const fn height(&self) -> usize {
        SCREEN_HEIGHT
    }

    /// Nominal frame rate in Hz (~59.90 Hz).
    #[must_use]
    pub const fn frame_rate(&self) -> f64 {
        FRAME_RATE_HZ
    }

    /// Output audio sample rate in Hz (48,000 Hz stereo).
    #[must_use]
    pub const fn sound_rate(&self) -> f64 {
        AUDIO_RATE_HZ as f64
    }

    /// Preferred screen rotation declared by the cartridge header.
    #[must_use]
    pub const fn rotation(&self) -> Rotation {
        self.cart.rotation
    }

    /// Cartridge title from the LNX header (if present).
    #[must_use]
    pub fn title(&self) -> &str {
        &self.cart.title
    }

    /// Current 160×102 RGBA8 framebuffer (`160 * 102 * 4` bytes).
    #[must_use]
    pub fn picture_rgba(&self) -> &[u8] {
        &self.mikey.framebuffer
    }

    /// Writes the current frame into `dst` (RGBA8) rotated by `rotation`, returning `(width, height)`.
    pub fn write_picture_rgba(&self, rotation: Rotation, dst: &mut [u8]) -> (usize, usize) {
        let src = &self.mikey.framebuffer;
        match rotation {
            Rotation::None => {
                dst[..src.len()].copy_from_slice(src);
                (SCREEN_WIDTH, SCREEN_HEIGHT)
            }
            Rotation::Left => {
                // 90° CCW: (x, y) -> (y, W - 1 - x), output is H x W (102 x 160).
                let out_w = SCREEN_HEIGHT;
                for y in 0..SCREEN_HEIGHT {
                    for x in 0..SCREEN_WIDTH {
                        let s = (y * SCREEN_WIDTH + x) * 4;
                        let dx = y;
                        let dy = (SCREEN_WIDTH - 1) - x;
                        let d = (dy * out_w + dx) * 4;
                        dst[d..d + 4].copy_from_slice(&src[s..s + 4]);
                    }
                }
                (SCREEN_HEIGHT, SCREEN_WIDTH)
            }
            Rotation::Right => {
                // 90° CW: (x, y) -> (H - 1 - y, x), output is H x W (102 x 160).
                let out_w = SCREEN_HEIGHT;
                for y in 0..SCREEN_HEIGHT {
                    for x in 0..SCREEN_WIDTH {
                        let s = (y * SCREEN_WIDTH + x) * 4;
                        let dx = (SCREEN_HEIGHT - 1) - y;
                        let dy = x;
                        let d = (dy * out_w + dx) * 4;
                        dst[d..d + 4].copy_from_slice(&src[s..s + 4]);
                    }
                }
                (SCREEN_HEIGHT, SCREEN_WIDTH)
            }
            Rotation::Flipped => {
                // 180° flip: (x, y) -> (W - 1 - x, H - 1 - y), output is W x H (160 x 102).
                let total = SCREEN_WIDTH * SCREEN_HEIGHT;
                for i in 0..total {
                    let s = i * 4;
                    let d = (total - 1 - i) * 4;
                    dst[d..d + 4].copy_from_slice(&src[s..s + 4]);
                }
                (SCREEN_WIDTH, SCREEN_HEIGHT)
            }
        }
    }

    /// Returns tightly packed RGB8 bytes rotated by `rotation`, along with `(width, height)`.
    #[must_use]
    pub fn picture_rgb(&self, rotation: Rotation) -> (usize, usize, Vec<u8>) {
        let mut rgba = vec![0u8; SCREEN_WIDTH * SCREEN_HEIGHT * 4];
        let (w, h) = self.write_picture_rgba(rotation, &mut rgba);
        let mut rgb = Vec::with_capacity(w * h * 3);
        for px in rgba.as_chunks::<4>().0 {
            rgb.extend_from_slice(&px[..3]);
        }
        (w, h, rgb)
    }

    /// Interleaved 48 kHz stereo `i16` samples generated during the last frame.
    #[must_use]
    pub fn audio(&self) -> &[i16] {
        &self.mikey.audio_samples
    }

    /// Raw EEPROM save data (empty if cartridge has no EEPROM).
    #[must_use]
    pub fn save_data(&self) -> &[u8] {
        self.cart.eeprom.data()
    }

    /// Loads previously persisted EEPROM save bytes.
    pub fn load_save(&mut self, saved: &[u8]) {
        self.cart.eeprom.load_data(saved);
    }

    /// Steps a single 65SC02 instruction (for developer diagnostics).
    pub fn step_one(&mut self) {
        if self.try_hle_boot_trap() {
            return;
        }
        let mut bus = LynxBus {
            ram: &mut self.ram,
            mikey: &mut self.mikey,
            suzy: &mut self.suzy,
            cart: &mut self.cart,
            rom_access_count: &mut self.rom_access_count,
            master_ticks: &mut self.master_ticks,
            pending_ticks: 0,
            next_event: 1,
        };
        bus.next_event = bus.mikey.next_event_ticks();
        self.cpu.step(&mut bus);
        bus.flush_mikey();
    }

    /// Traps calls into the HLE boot ROM routines while boot ROM is mapped:
    /// - `$FE00`: `SET_CART_BLOCK(A)` — shifts `A` into the cartridge address register and returns.
    /// - `$FE4A`: decrypts the next encrypted stage-0 frame into ZP `($05:$06)` and jumps there.
    #[inline]
    fn try_hle_boot_trap(&mut self) -> bool {
        if self.mikey.mapctl & 0x04 != 0 {
            return false;
        }
        match self.cpu.pc {
            0xFE00 => {
                self.cart.select_block(self.cpu.a);
                // Let the CPU execute the stub `0x60` (`RTS`) at `$FE00` on this step so stack
                // and cycle timing stay exact, without re-triggering on the same address.
                false
            }
            0xFE4A => {
                if let Some(dest) = boot::trap_fe4a(&mut self.cart, &mut self.ram) {
                    self.cpu.pc = dest;
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    /// Advances the console by one video frame (until Timer 2 completes a frame or safety cap).
    pub fn run_frame(&mut self, input: Input) {
        self.suzy.input = input;
        self.mikey.audio_samples.clear();
        self.mikey.frame_complete = false;

        let start_ticks = self.master_ticks;
        let next_event = self.mikey.next_event_ticks();
        let mut bus = LynxBus {
            ram: &mut self.ram,
            mikey: &mut self.mikey,
            suzy: &mut self.suzy,
            cart: &mut self.cart,
            rom_access_count: &mut self.rom_access_count,
            master_ticks: &mut self.master_ticks,
            pending_ticks: 0,
            next_event,
        };

        let mut prev_pc: u16 = 0;
        let mut last_loop_pc: u16 = 0xFFFF;
        let mut rejected_loop_pc: u16 = 0xFFFF;

        while !bus.mikey.frame_complete
            && (*bus.master_ticks + u64::from(bus.pending_ticks) - start_ticks) < MAX_FRAME_TICKS
        {
            if bus.mikey.cpu_sleep {
                bus.flush_mikey();
                if bus.mikey.cpu_sleep {
                    if bus.suzy.pending_ticks > 0 {
                        // Account for Suzy bus hold cycles while advancing Mikey timers/audio.
                        // Coalesce quiet 64-tick chunks strictly before the next Mikey event so
                        // crossing chunks still run at exact 64-tick granularity.
                        let chunk = if bus.mikey.irq_pending == 0 {
                            let quiet = bus.next_event.saturating_sub(1);
                            let rem_frame = MAX_FRAME_TICKS
                                .saturating_sub(*bus.master_ticks - start_ticks)
                                .min(u64::from(u32::MAX))
                                as u32;
                            if bus.suzy.pending_ticks <= quiet
                                && bus.suzy.pending_ticks <= rem_frame
                            {
                                bus.suzy.pending_ticks
                            } else {
                                let coalesced =
                                    quiet.min(bus.suzy.pending_ticks).min(rem_frame) & !63;
                                if coalesced >= 64 {
                                    coalesced
                                } else {
                                    bus.suzy.pending_ticks.min(64)
                                }
                            }
                        } else {
                            bus.suzy.pending_ticks.min(64)
                        };
                        bus.suzy.pending_ticks -= chunk;
                        bus.mikey.step(chunk, bus.ram);
                        *bus.master_ticks += u64::from(chunk);
                        bus.next_event = bus.mikey.next_event_ticks();
                        if bus.suzy.pending_ticks == 0 {
                            bus.mikey.cpu_sleep = false;
                        }
                        continue;
                    }
                    // Suzy is already idle; CPUSLEEP does not stall an idle bus.
                    bus.mikey.cpu_sleep = false;
                }
            }

            let pc = self.cpu.pc;
            if bus.mikey.mapctl & 0x04 == 0 && pc >= 0xFE00 {
                match pc {
                    0xFE00 => {
                        bus.flush_mikey();
                        bus.cart.select_block(self.cpu.a);
                    }
                    0xFE4A => {
                        bus.flush_mikey();
                        if let Some(dest) = boot::trap_fe4a(bus.cart, bus.ram) {
                            self.cpu.pc = dest;
                            prev_pc = dest;
                            continue;
                        }
                    }
                    _ => {}
                }
            } else if pc <= prev_pc && !bus.mikey.irq() {
                if pc == last_loop_pc && pc != rejected_loop_pc {
                    let suzy_mapped = bus.suzy_mapped();
                    let joy_val = bus.suzy.peek_joystick();
                    let sw_val = bus.suzy.input.switches & 0x01;
                    let ram_ref: &[u8; 0x10000] = bus.ram;
                    if let Some(wait) = self.cpu.waiting(|addr| {
                        if addr < 0xFC00 {
                            Some(ram_ref[usize::from(addr)])
                        } else if suzy_mapped && addr == 0xFCB0 {
                            Some(joy_val)
                        } else if suzy_mapped && addr == 0xFCB1 {
                            Some(sw_val)
                        } else {
                            None
                        }
                    }) {
                        bus.flush_mikey();
                        let elapsed = *bus.master_ticks - start_ticks;
                        let frame_rem = MAX_FRAME_TICKS.saturating_sub(elapsed);
                        let safe = u64::from(bus.mikey.ticks_until_irq_or_frame()).min(frame_rem);
                        let pass_ticks = wait.cycles() * 4;
                        // Leave at least the final pass before any event so IRQ/frame edges run exact.
                        let passes = safe.saturating_sub(1) / pass_ticks;
                        if passes > 0 {
                            let skip = (passes * pass_ticks) as u32;
                            bus.mikey.advance_cpu_ticks(skip, bus.ram);
                            *bus.master_ticks += u64::from(skip);
                            bus.next_event = bus.mikey.next_event_ticks();
                            self.cpu.pass_waits(&wait, passes);
                            last_loop_pc = 0xFFFF;
                            rejected_loop_pc = 0xFFFF;
                            prev_pc = self.cpu.pc;
                            continue;
                        }
                    } else {
                        rejected_loop_pc = pc;
                    }
                }
                if pc != last_loop_pc {
                    last_loop_pc = pc;
                    rejected_loop_pc = 0xFFFF;
                }
            }

            prev_pc = pc;
            self.cpu.step(&mut bus);
        }
        bus.flush_mikey();
    }

    /// Serializes full console state to `forge-state` bytes.
    #[must_use]
    pub fn save_state(&mut self) -> Vec<u8> {
        let mut io = StateIo::save();
        self.state(&mut io);
        io.into_bytes()
    }

    /// Restores full console state from `forge-state` bytes.
    pub fn load_state(&mut self, bytes: &[u8]) -> Result<(), String> {
        let mut copy = self.clone();
        let mut io = StateIo::load(bytes.to_vec());
        copy.state(&mut io);
        if let Some(err) = io.failed() {
            return Err(err.to_owned());
        }
        *self = copy;
        Ok(())
    }
}

impl Stateful for Lynx {
    fn state(&mut self, io: &mut StateIo) {
        io.section(*b"LYNX", 1, |io, _| {
            self.cpu.state(io);
            io.bytes(&mut self.ram);
            self.mikey.state(io);
            self.suzy.state(io);
            self.cart.state(io);
            self.rom_access_count.state(io);
            self.master_ticks.state(io);
        });
    }
}

struct ResetBus {
    lo: u8,
    hi: u8,
}

impl Bus for ResetBus {
    fn read(&mut self, address: u16) -> u8 {
        match address {
            0xFFFC => self.lo,
            0xFFFD => self.hi,
            _ => 0,
        }
    }
    fn write(&mut self, _address: u16, _value: u8) {}
}

/// Bus adapter connecting `forge-6502` to Mikey, Suzy, RAM, and `MAPCTL` (`$FFF9`).
struct LynxBus<'a> {
    ram: &'a mut [u8; 0x10000],
    mikey: &'a mut Mikey,
    suzy: &'a mut Suzy,
    cart: &'a mut Cartridge,
    rom_access_count: &'a mut u64,
    master_ticks: &'a mut u64,
    /// Batched 16 MHz master ticks (multiples of 4) not yet applied to Mikey.
    pending_ticks: u32,
    /// Minimum ticks until the next Mikey timer/audio borrow or 48 kHz sample boundary.
    next_event: u32,
}

impl LynxBus<'_> {
    #[inline(always)]
    fn tick_fast(&mut self, ticks: u32) {
        self.pending_ticks += ticks;
        if self.pending_ticks >= self.next_event {
            self.flush_mikey();
        }
    }

    #[inline(never)]
    fn flush_mikey(&mut self) {
        let ticks = self.pending_ticks;
        if ticks > 0 {
            self.pending_ticks = 0;
            self.mikey.step_cpu_batch(ticks, self.ram);
            *self.master_ticks += u64::from(ticks);
            self.next_event = self.mikey.next_event_ticks();
        }
    }

    #[inline]
    fn suzy_mapped(&self) -> bool {
        self.mikey.mapctl & 0x01 == 0
    }

    #[inline]
    fn mikey_mapped(&self) -> bool {
        self.mikey.mapctl & 0x02 == 0
    }

    #[inline]
    fn rom_mapped(&self) -> bool {
        self.mikey.mapctl & 0x04 == 0
    }

    #[inline]
    fn vectors_mapped(&self) -> bool {
        self.mikey.mapctl & 0x08 == 0
    }
}

impl Bus for LynxBus<'_> {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        if address < 0xFC00 {
            let value = self.ram[usize::from(address)];
            self.tick_fast(4);
            return value;
        }
        self.flush_mikey();
        let value = match address {
            0xFC00..=0xFCFF if self.suzy_mapped() => self.suzy.read(address, self.cart),
            0xFD00..=0xFDFF if self.mikey_mapped() => self.mikey.read(address, self.cart),
            0xFE00..=0xFFF7 if self.rom_mapped() => {
                *self.rom_access_count += 1;
                // Minimal HLE stub: RTS (`0x60`) so stray calls return cleanly.
                0x60
            }
            0xFFF9 => self.mikey.mapctl,
            0xFFFA..=0xFFFF if self.vectors_mapped() => {
                // Default HLE boot vectors point to $FE00.
                match address {
                    0xFFFA | 0xFFFC | 0xFFFE => 0x00,
                    _ => 0xFE,
                }
            }
            _ => self.ram[usize::from(address)],
        };
        // 4 MHz CPU bus cycle = 4 ticks of 16 MHz master clock.
        self.tick_fast(4);
        value
    }

    #[inline]
    fn write(&mut self, address: u16, value: u8) {
        if address < 0xFC00 {
            self.ram[usize::from(address)] = value;
            self.tick_fast(4);
            return;
        }
        self.flush_mikey();
        match address {
            0xFC00..=0xFCFF if self.suzy_mapped() => {
                self.suzy.write(address, value, self.ram, self.cart);
            }
            0xFD00..=0xFDFF if self.mikey_mapped() => {
                self.mikey.write(address, value, self.cart);
                self.next_event = self.mikey.next_event_ticks();
            }
            0xFFF9 => {
                self.mikey.mapctl = value;
            }
            _ => {
                self.ram[usize::from(address)] = value;
            }
        }
        self.tick_fast(4);
    }

    #[inline]
    fn irq(&mut self) -> bool {
        self.mikey.irq()
    }

    #[inline]
    fn program(&mut self, address: u16) -> Option<[u8; 3]> {
        // Above stack ($0100..$01FF) and below I/O ($FC00..$FFFF), instruction opcode and operand
        // fetches are plain RAM and occur before any non-stack write in that instruction.
        if (0x0200..=0xFBFD).contains(&address) {
            let a = usize::from(address);
            Some([self.ram[a], self.ram[a + 1], self.ram[a + 2]])
        } else {
            None
        }
    }

    #[inline(always)]
    fn read_known(&mut self, _address: u16, value: u8) -> u8 {
        self.tick_fast(4);
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suzy_unsigned_and_signed_multiply_and_divide() {
        let mut suzy = Suzy::new();
        let mut ram = [0u8; 0x10000];
        let mut cart = Cartridge::load(&vec![0u8; 512]).unwrap();

        // Unsigned 1000 * 250 = 250_000 (0x0003_D090)
        suzy.write(0xFC92, 0x00, &mut ram, &mut cart); // unsigned, no accumulate
        suzy.write(0xFC52, 0xE8, &mut ram, &mut cart); // MATHD = 0xE8
        suzy.write(0xFC53, 0x03, &mut ram, &mut cart); // MATHC = 0x03 -> CD = 1000
        suzy.write(0xFC54, 0xFA, &mut ram, &mut cart); // MATHB = 250
        suzy.write(0xFC55, 0x00, &mut ram, &mut cart); // MATHA = 0 -> triggers multiply
        let efgh = u32::from_be_bytes([
            suzy.read(0xFC63, &mut cart),
            suzy.read(0xFC62, &mut cart),
            suzy.read(0xFC61, &mut cart),
            suzy.read(0xFC60, &mut cart),
        ]);
        assert_eq!(efgh, 250_000);

        // Divide 250_000 / 300 = 833 rem 100
        suzy.write(0xFC56, 0x2C, &mut ram, &mut cart); // MATHP = 0x2C
        suzy.write(0xFC57, 0x01, &mut ram, &mut cart); // MATHN = 0x01 -> NP = 300
        suzy.write(0xFC63, suzy.math_e, &mut ram, &mut cart); // triggers divide
        let abcd = u32::from_be_bytes([
            suzy.read(0xFC55, &mut cart),
            suzy.read(0xFC54, &mut cart),
            suzy.read(0xFC53, &mut cart),
            suzy.read(0xFC52, &mut cart),
        ]);
        let jklm = u32::from_be_bytes([
            suzy.read(0xFC6F, &mut cart),
            suzy.read(0xFC6E, &mut cart),
            suzy.read(0xFC6D, &mut cart),
            suzy.read(0xFC6C, &mut cart),
        ]);
        assert_eq!(abcd, 833);
        assert_eq!(jklm, 100);

        // Signed (-100) * 50 = -5000
        suzy.write(0xFC92, 0x80, &mut ram, &mut cart); // SIGNMATH
        let neg100 = (-100i16) as u16;
        suzy.write(0xFC52, neg100 as u8, &mut ram, &mut cart);
        suzy.write(0xFC53, (neg100 >> 8) as u8, &mut ram, &mut cart);
        suzy.write(0xFC54, 50, &mut ram, &mut cart);
        suzy.write(0xFC55, 0, &mut ram, &mut cart);
        let prod = i32::from_be_bytes([
            suzy.read(0xFC63, &mut cart),
            suzy.read(0xFC62, &mut cart),
            suzy.read(0xFC61, &mut cart),
            suzy.read(0xFC60, &mut cart),
        ]);
        assert_eq!(prod, -5000);
    }

    #[test]
    fn suzy_renders_packed_sprite_and_mikey_scans_it_to_rgba() {
        // Build a BLL `.o` homebrew program that sets palette[1] = bright orange,
        // points DISPADR & VIDBAS to $2000, paints a 4x2 solid packed sprite at (0,0),
        // then loops forever.
        let mut prog = vec![0x80, 0x08, 0x02, 0x00, 0x00, 0x40, b'B', b'S', b'9', b'3'];
        // Simple 65SC02 program at $0200:
        // LDA #$09; STA $FDA1 (G=9); LDA #$0F; STA $FDB1 (B=0, R=F) -> orange
        // LDA #$00; STA $FD94; STA $FC08; LDA #$20; STA $FD95; STA $FC09 (DISPADR=VIDBAS=$2000)
        // LDA #$0D; STA $FD92 (DISPCTL=color 4bit DMA)
        // LDA #$01; STA $FC90 (SUZYBUSEN=1)
        // LDA #$00; STA $FC10; LDA #$03; STA $FC11 (SCBNEXT=$0300)
        // LDA #$01; STA $FC91 (SPRGO)
        // loop: BRA loop
        prog.extend_from_slice(&[
            0xA9, 0x09, 0x8D, 0xA1, 0xFD, // G[1] = 9
            0xA9, 0x0F, 0x8D, 0xB1, 0xFD, // BR[1] = 0x0F (R=15, B=0)
            0xA9, 0x00, 0x8D, 0x94, 0xFD, 0x8D, 0x08, 0xFC, // lo = $00
            0xA9, 0x20, 0x8D, 0x95, 0xFD, 0x8D, 0x09, 0xFC, // hi = $20
            0xA9, 0x0D, 0x8D, 0x92, 0xFD, // DISPCTL = $0D
            0xA9, 0x01, 0x8D, 0x90, 0xFC, // SUZYBUSEN = 1
            0xA9, 0x00, 0x8D, 0x10, 0xFC, // SCBNEXTL = $00
            0xA9, 0x03, 0x8D, 0x11, 0xFC, // SCBNEXTH = $03
            0xA9, 0x01, 0x8D, 0x91, 0xFC, // SPRGO = 1
            0x80, 0xFE, // BRA -2
        ]);
        let mut lynx = Lynx::load(&prog).expect("valid BLL .o");
        // Put SCB at $0300: 4bpp NORMAL, packed, REHV, load palette
        // SPRCTL0 = 0xC4 (4bpp NORMAL), SPRCTL1 = 0x10 (packed, REHV), SPRCOLL = 0x20 (no coll)
        // SCBNEXT = $0000, SPRDLINE = $0340, HPOS = 0, VPOS = 0, HSIZ = $0100, VSIZ = $0100
        let scb: [u8; 23] = [
            0xC4, 0x10, 0x20, 0x00, 0x00, 0x40, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00,
            0x01, // palette (identity 0..15):
            0x01, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF,
        ];
        lynx.ram[0x0300..0x0300 + scb.len()].copy_from_slice(&scb);
        // Packed sprite at $0340: 2 lines of 4 pixels of pen 1
        // 5-bit header 0_0011 (RLE, count=4) + 4-bit pixel 0001 + 5-bit EOL 00000 + 2 pad bits:
        // bits: 00011_0001_00000_00 = 0x18, 0x80 -> line_offset = 3 (1 + 2 bytes)
        let sprite_data: [u8; 7] = [0x03, 0x18, 0x80, 0x03, 0x18, 0x80, 0x00];
        lynx.ram[0x0340..0x0340 + sprite_data.len()].copy_from_slice(&sprite_data);

        lynx.run_frame(Input::default());
        lynx.run_frame(Input::default());

        // Top-left 4x2 pixels should be orange [0xFF, 0x99, 0x00, 0xFF]
        let rgba = lynx.picture_rgba();
        for y in 0..2 {
            for x in 0..4 {
                let p = (y * SCREEN_WIDTH + x) * 4;
                assert_eq!(&rgba[p..p + 4], &[0xFF, 0x99, 0x00, 0xFF], "pixel ({x},{y})");
            }
            let p4 = (y * SCREEN_WIDTH + 4) * 4;
            assert_eq!(&rgba[p4..p4 + 4], &[0x00, 0x00, 0x00, 0xFF], "bg ({y})");
        }
        // Verify savestate round-trip
        let saved = lynx.save_state();
        let mut clone = Lynx::load(&prog).unwrap();
        clone.load_state(&saved).expect("state load ok");
        assert_eq!(clone.cpu, lynx.cpu);
        assert_eq!(clone.ram, lynx.ram);
    }

    #[test]
    fn suzy_literal_1x1_stops_before_trailing_zero_nibble() {
        let mut suzy = Suzy::new();
        let mut ram = [0u8; 0x10000];
        let mut cart = Cartridge::load(&vec![0u8; 512]).unwrap();

        suzy.write(0xFC08, 0x00, &mut ram, &mut cart); // VIDBAS = $2000
        suzy.write(0xFC09, 0x20, &mut ram, &mut cart);
        suzy.write(0xFC90, 0x01, &mut ram, &mut cart); // SUZYBUSEN = 1
        suzy.write(0xFC10, 0x00, &mut ram, &mut cart); // SCBNEXT = $0300
        suzy.write(0xFC11, 0x03, &mut ram, &mut cart);

        // 4bpp NONCOLL, LITERAL | REHV, 1x1 literal scaled 4x1 (HSIZ=$0400, VSIZ=$0100), pen[0]=5
        let scb: [u8; 23] = [
            0xC5, 0x90, 0x20, 0x00, 0x00, 0x40, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00,
            0x01, 0x51, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF,
        ];
        ram[0x0300..0x0300 + scb.len()].copy_from_slice(&scb);
        // 1 data byte (0x00): high nibble is pixel 0 (raw=0 -> pen=5), low nibble is EOL padding.
        ram[0x0340..0x0343].copy_from_slice(&[0x02, 0x00, 0x00]);

        suzy.write(0xFC91, 0x01, &mut ram, &mut cart); // SPRGO

        // Pixels 0..4 (bytes $2000, $2001) should be pen 5; pixels 4..8 ($2002, $2003) stay 0.
        assert_eq!(ram[0x2000], 0x55);
        assert_eq!(ram[0x2001], 0x55);
        assert_eq!(ram[0x2002], 0x00);
        assert_eq!(ram[0x2003], 0x00);
    }

    #[test]
    fn mikey_oneshot_timer_retriggers_and_uart_takes_11_bits() {
        let mut mikey = Mikey::new();
        let ram = [0u8; 0x10000];
        let mut cart = Cartridge::load(&vec![0u8; 512]).unwrap();

        // Configure Timer 1 as one-shot (ENABLE_INT | ENABLE_COUNT, 1 us, no reload).
        mikey.write(0xFD04, 0x00, &mut cart); // TIM1BKUP = 0
        mikey.write(0xFD06, 0x02, &mut cart); // TIM1CNT = 2
        mikey.write(0xFD05, 0x88, &mut cart); // ENABLE_INT | ENABLE_COUNT, 1 us
        mikey.step(16 * 3, &ram); // 2 -> 1 -> 0 -> borrow!
        assert_ne!(mikey.irq_pending & (1 << 1), 0);
        mikey.write(0xFD80, 1 << 1, &mut cart); // clear IRQ 1
        // Reload count WITHOUT RESET_DONE: must fire a second one-shot IRQ.
        mikey.write(0xFD06, 0x01, &mut cart);
        mikey.step(16 * 2, &ram); // 1 -> 0 -> borrow!
        assert_ne!(mikey.irq_pending & (1 << 1), 0);

        // Configure Timer 4 at 2 us (bk=1) and send a ComLynx byte.
        mikey.write(0xFD10, 0x01, &mut cart);
        mikey.write(0xFD12, 0x01, &mut cart);
        mikey.write(0xFD11, 0x18, &mut cart);
        mikey.write(0xFD8C, 0x54, &mut cart); // RXINTEN | PAREN | TXOPEN
        mikey.write(0xFD80, 0xFF, &mut cart);
        mikey.write(0xFD8D, 0xA5, &mut cart);
        assert_eq!(mikey.read(0xFD8C, &cart) & 0xC0, 0x00); // busy, RX not ready yet
        mikey.step(16 * 2 * 40, &ram); // mid-frame: still shifting
        assert_eq!(mikey.read(0xFD8C, &cart) & 0x40, 0x00);
        mikey.step(16 * 2 * 50, &ram); // >88 Timer 4 ticks: echoed!
        assert_eq!(mikey.read(0xFD8C, &cart) & 0xC0, 0xC0); // TXRDY | RXRDY
        assert_eq!(mikey.read(0xFD8D, &cart), 0xA5);
        assert_ne!(mikey.irq_pending & (1 << 4), 0);
    }

    #[test]
    fn suzy_sprsys_lefthand_inverts_dpad_bits_but_keeps_action_buttons() {
        use crate::input::joy;

        let mut suzy = Suzy::new();
        let mut ram = [0u8; 0x10000];
        let mut cart = Cartridge::load(&vec![0u8; 512]).unwrap();

        // With LEFTHAND=0 (bit 3 clear), JOYSTICK returns raw bits.
        suzy.write(0xFC92, 0x00, &mut ram, &mut cart);
        for &bit in
            &[joy::UP, joy::DOWN, joy::LEFT, joy::RIGHT, joy::OPT1, joy::OPT2, joy::B, joy::A]
        {
            suzy.input = Input { joystick: bit, switches: 0 };
            assert_eq!(suzy.read(0xFCB0, &mut cart), bit);
        }

        // With LEFTHAND=1 (bit 3 set), Up<->Down and Left<->Right swap; action/option stay fixed.
        suzy.write(0xFC92, 0x08, &mut ram, &mut cart);
        assert_eq!(suzy.read(0xFC92, &mut cart) & 0x08, 0x08);
        let expected = [
            (joy::UP, joy::DOWN),
            (joy::DOWN, joy::UP),
            (joy::LEFT, joy::RIGHT),
            (joy::RIGHT, joy::LEFT),
            (joy::OPT1, joy::OPT1),
            (joy::OPT2, joy::OPT2),
            (joy::B, joy::B),
            (joy::A, joy::A),
        ];
        for (pressed, readback) in expected {
            suzy.input = Input { joystick: pressed, switches: 0 };
            assert_eq!(suzy.read(0xFCB0, &mut cart), readback);
        }
    }

    #[test]
    fn rotated_dpad_matches_screen_rotation_geometry() {
        use crate::input::joy;

        // 90° CCW (Rotation::Left): physical Right points Up on the rotated screen.
        let up = Input { joystick: joy::UP | joy::A, switches: 1 };
        assert_eq!(
            up.rotated(Rotation::Left),
            Input { joystick: joy::RIGHT | joy::A, switches: 1 }
        );
        assert_eq!(
            up.rotated(Rotation::Right),
            Input { joystick: joy::LEFT | joy::A, switches: 1 }
        );
        assert_eq!(
            up.rotated(Rotation::Flipped),
            Input { joystick: joy::DOWN | joy::A, switches: 1 }
        );

        let left = Input { joystick: joy::LEFT, switches: 0 };
        assert_eq!(left.rotated(Rotation::Left), Input { joystick: joy::UP, switches: 0 });
        assert_eq!(left.rotated(Rotation::Right), Input { joystick: joy::DOWN, switches: 0 });

        // Four consecutive 90° rotations return to identity.
        let all_dirs = [joy::UP, joy::DOWN, joy::LEFT, joy::RIGHT];
        for dir in all_dirs {
            let start = Input { joystick: dir, switches: 0 };
            let mut cur = start;
            for _ in 0..4 {
                cur = cur.rotated(Rotation::Left);
            }
            assert_eq!(cur, start);
            assert_eq!(start.rotated(Rotation::Left).rotated(Rotation::Right), start);
        }
    }

    #[test]
    fn mikey_audio_stereo_panning_mstereo_and_dc_blocking() {
        let mut mikey = Mikey::new();
        let ram = [0u8; 0x10000];
        let mut cart = Cartridge::load(&vec![0u8; 512]).unwrap();

        // Channel 0 square wave (`feed=0x01`, vol=64, 16 us clock, backup=70 -> ~440 Hz).
        mikey.write(0xFD20, 64, &mut cart); // AUD0VOL
        mikey.write(0xFD21, 0x01, &mut cart); // AUD0FEED (tap bit 0 -> square wave)
        mikey.write(0xFD24, 70, &mut cart); // AUD0BKUP
        mikey.write(0xFD25, 0x1C, &mut cart); // ENABLE_RELOAD | ENABLE_COUNT, 16 us (clk=4)

        // Mute Left (`MSTEREO = $F0`), enable Right (`bits 3..0 = 0`).
        mikey.write(0xFD50, 0xF0, &mut cart);
        for _ in 0..4000 {
            mikey.step(16, &ram);
        }
        let mut max_l = 0i16;
        let mut max_r = 0i16;
        for pair in mikey.audio_samples.as_chunks::<2>().0 {
            max_l = max_l.max(pair[0].abs());
            max_r = max_r.max(pair[1].abs());
        }
        assert_eq!(max_l, 0, "left ear muted by MSTEREO=$F0");
        assert!(max_r > 2000, "right ear audible: {max_r}");

        // Constant DC offset (direct PCM write with channel stopped) decays toward zero.
        mikey.reset_post_boot();
        mikey.write(0xFD22, 64, &mut cart); // AUD0OUT = +64 DC
        for _ in 0..400_000 {
            mikey.step(16, &ram);
        }
        let last_l = mikey.audio_samples[mikey.audio_samples.len() - 2];
        assert!(last_l.abs() < 32, "DC blocker should remove static offset, got {last_l}");
    }

    #[test]
    fn mikey_event_predictions_never_overshoot_and_batch_matches_single_steps() {
        let mut seed = 0x517C_C1B7_2722_0A95u64;
        let mut next_u32 = || -> u32 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as u32
        };
        let ram = [0xA5u8; 0x10000];
        let mut cart = Cartridge::load(&vec![0u8; 512]).unwrap();

        for case in 0..200 {
            let mut exact = Mikey::new();
            // Randomize timers 0..7 and audio 0..3 with mixed linked/unlinked/IRQ settings.
            for t in 0..8u16 {
                let bk = (next_u32() & 0x1F) as u8;
                let cnt = (next_u32() & 0x1F) as u8;
                let src = (next_u32() % 8) as u8;
                let flags = ((next_u32() & 1) as u8) << 7
                    | ((next_u32() & 1) as u8) << 4
                    | ((next_u32() & 1) as u8) << 3;
                exact.write(0xFD00 + t * 4, bk, &mut cart);
                exact.write(0xFD02 + t * 4, cnt, &mut cart);
                exact.write(0xFD01 + t * 4, flags | src, &mut cart);
            }
            for a in 0..4u16 {
                let vol = (next_u32() & 0x3F) as u8;
                let feed = (next_u32() & 0xFF) as u8;
                let bk = (next_u32() & 0x1F) as u8;
                let cnt = (next_u32() & 0x1F) as u8;
                let src = (next_u32() % 8) as u8;
                let ca = ((next_u32() & 1) as u8) << 4 | ((next_u32() & 1) as u8) << 3 | src;
                exact.write(0xFD20 + a * 8, vol, &mut cart);
                exact.write(0xFD21 + a * 8, feed, &mut cart);
                exact.write(0xFD24 + a * 8, bk, &mut cart);
                exact.write(0xFD26 + a * 8, cnt, &mut cart);
                exact.write(0xFD25 + a * 8, ca, &mut cart);
            }
            exact.irq_pending = 0;
            exact.frame_complete = false;
            exact.audio_samples.clear();

            // 1. Verify ticks_until_irq_or_frame never predicts later than the true first IRQ/frame.
            let mut probe = exact.clone();
            let safe = probe.ticks_until_irq_or_frame().min(2000);
            let safe_4 = safe.saturating_sub(1) & !3;
            for _ in 0..(safe_4 / 4) {
                probe.step(4, &ram);
                assert_eq!(
                    probe.irq_pending, 0,
                    "case {case}: IRQ fired before ticks_until_irq_or_frame={safe}"
                );
                assert!(
                    !probe.frame_complete,
                    "case {case}: frame_complete before ticks_until_irq_or_frame={safe}"
                );
            }

            // 2. Verify advance_cpu_ticks produces bit-exact state/audio/video vs 4-tick stepping.
            let total = ((next_u32() % 120) + 1) * 4;
            let mut batched = exact.clone();
            for _ in 0..(total / 4) {
                exact.step(4, &ram);
            }
            batched.advance_cpu_ticks(total, &ram);
            assert_eq!(batched.irq_pending, exact.irq_pending, "case {case} irq");
            assert_eq!(batched.frame_complete, exact.frame_complete, "case {case} frame");
            assert_eq!(batched.timers, exact.timers, "case {case} timers");
            assert_eq!(batched.audio, exact.audio, "case {case} audio");
            assert_eq!(batched.audio_samples, exact.audio_samples, "case {case} samples");
            assert_eq!(batched.framebuffer, exact.framebuffer, "case {case} framebuffer");
        }
    }

    #[test]
    fn mikey_on_hblank_fast_slices_match_wrapping_normal_flipped_and_dma_off() {
        let mut ram = [0u8; 0x10000];
        for (i, b) in ram.iter_mut().enumerate() {
            *b = ((i.wrapping_mul(29)) ^ (i >> 4)) as u8;
        }
        let mut cart = Cartridge::load(&vec![0u8; 512]).unwrap();

        for (dispctl, dispadr) in [
            (0x0Du8, 0x2000u16), // normal contiguous
            (0x0Du8, 0xFFD0u16), // normal wrapping past 0xFFFF
            (0x0Fu8, 0x4000u16), // flipped contiguous
            (0x0Fu8, 0x0010u16), // flipped wrapping below 0x0000
            (0x0Cu8, 0x2000u16), // DMA disabled
        ] {
            let mut m = Mikey::new();
            for p in 0..16u16 {
                m.write(0xFDA0 + p, p as u8, &mut cart);
                m.write(0xFDB0 + p, ((p << 4) | (15 - p)) as u8, &mut cart);
            }
            m.write(0xFD92, dispctl, &mut cart);
            m.write(0xFD94, dispadr as u8, &mut cart);
            m.write(0xFD95, (dispadr >> 8) as u8, &mut cart);
            // Step through 5 scanlines (lines 104, 103, 102 latch, 101 row 0, 100 row 1).
            for _ in 0..5 {
                m.step(159 * 16, &ram);
            }
            let dma_en = dispctl & 0x01 != 0;
            let flipped = dispctl & 0x02 != 0;
            let mut ref_addr = if flipped { (dispadr & 0xFFFC) | 0x0003 } else { dispadr & 0xFFFC };
            for row in 0..2usize {
                for bx in 0..80usize {
                    let p0 = (row * SCREEN_WIDTH + bx * 2) * 4;
                    if !dma_en {
                        assert_eq!(&m.framebuffer[p0..p0 + 8], &[0, 0, 0, 255, 0, 0, 0, 255]);
                    } else {
                        let byte = ram[usize::from(ref_addr)];
                        ref_addr = if flipped {
                            ref_addr.wrapping_sub(1)
                        } else {
                            ref_addr.wrapping_add(1)
                        };
                        let (c0, c1) = if flipped {
                            (usize::from(byte & 0x0F), usize::from(byte >> 4))
                        } else {
                            (usize::from(byte >> 4), usize::from(byte & 0x0F))
                        };
                        assert_eq!(&m.framebuffer[p0..p0 + 4], &m.pal_rgba[c0]);
                        assert_eq!(&m.framebuffer[p0 + 4..p0 + 8], &m.pal_rgba[c1]);
                    }
                }
            }
        }
    }

    #[test]
    fn mikey_constant_mix_audio_shortcut_handles_mid_window_writes_and_state_reload() {
        let ram = [0u8; 0x10000];
        let mut cart = Cartridge::load(&vec![0u8; 512]).unwrap();
        let mut a = Mikey::new();
        a.write(0xFD22, 40, &mut cart); // AUD0OUT = 40
        // Step halfway into a 48 kHz sample window (~160 of 333.33 ticks).
        a.step(160, &ram);
        // Save state mid-window and load into `b`.
        let mut io = StateIo::save();
        a.state(&mut io);
        let bytes = io.into_bytes();
        let mut b = Mikey::new();
        let mut load_io = StateIo::load(bytes);
        b.state(&mut load_io);
        assert!(load_io.failed().is_none());

        // Mutate audio mid-window on both and complete several sample windows.
        a.write(0xFD22, 100, &mut cart);
        b.write(0xFD22, 100, &mut cart);
        for _ in 0..10 {
            a.step(200, &ram);
            b.step(200, &ram);
        }
        assert_eq!(a.audio_samples, b.audio_samples);
        assert!(!a.audio_samples.is_empty());
    }

    #[test]
    fn cpusleep_coalescing_matches_64_tick_stepping_with_active_audio_and_irqs() {
        let ram = [0x3Cu8; 0x10000];
        let mut cart = Cartridge::load(&vec![0u8; 512]).unwrap();
        let mut seed = 0xCAFE_1234_5678_9ABCu64;
        let mut next_u32 = || -> u32 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as u32
        };

        for case in 0..64 {
            let mut ref_m = Mikey::new();
            ref_m.write(0xFD20, ((next_u32() & 0x3F) + 1) as u8, &mut cart);
            ref_m.write(0xFD21, (next_u32() & 0xFF) as u8, &mut cart);
            ref_m.write(0xFD24, ((next_u32() & 0x3F) + 1) as u8, &mut cart);
            ref_m.write(0xFD25, 0x18 | ((next_u32() % 6) as u8), &mut cart);
            if case % 3 == 0 {
                // Enable Timer 0 HBlank IRQ to test mid-sleep wake-up.
                ref_m.write(0xFD01, 0x98, &mut cart);
            }
            ref_m.cpu_sleep = true;

            let mut fast_m = ref_m.clone();
            let pending = (next_u32() % 6000) + 1;

            let mut ref_pending = pending;
            while ref_m.cpu_sleep && ref_pending > 0 {
                let chunk = ref_pending.min(64);
                ref_pending -= chunk;
                ref_m.step(chunk, &ram);
                if ref_pending == 0 {
                    ref_m.cpu_sleep = false;
                }
            }

            let mut fast_pending = pending;
            let mut next_ev = fast_m.next_event_ticks();
            while fast_m.cpu_sleep && fast_pending > 0 {
                let chunk = if fast_m.irq_pending == 0 {
                    let quiet = next_ev.saturating_sub(1);
                    if fast_pending <= quiet {
                        fast_pending
                    } else {
                        let coalesced = quiet.min(fast_pending) & !63;
                        if coalesced >= 64 { coalesced } else { fast_pending.min(64) }
                    }
                } else {
                    fast_pending.min(64)
                };
                fast_pending -= chunk;
                fast_m.step(chunk, &ram);
                next_ev = fast_m.next_event_ticks();
                if fast_pending == 0 {
                    fast_m.cpu_sleep = false;
                }
            }

            assert_eq!(fast_pending, ref_pending, "case {case} pending");
            assert_eq!(fast_m.cpu_sleep, ref_m.cpu_sleep, "case {case} sleep");
            assert_eq!(fast_m.irq_pending, ref_m.irq_pending, "case {case} irq");
            assert_eq!(fast_m.timers, ref_m.timers, "case {case} timers");
            assert_eq!(fast_m.audio, ref_m.audio, "case {case} audio");
            assert_eq!(fast_m.audio_samples, ref_m.audio_samples, "case {case} samples");
            assert_eq!(fast_m.framebuffer, ref_m.framebuffer, "case {case} fb");
        }
    }
}
