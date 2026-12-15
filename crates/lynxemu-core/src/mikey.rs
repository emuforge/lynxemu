//! Atari Lynx Mikey ASIC (`$FD00–$FDFF`): 8 chainable timers, 4-channel LFSR stereo audio,
//! 160×102 4bpp 12-bit-RGB LCD scanout, interrupt controller, I/O port, and ComLynx UART.
//!
//! Written from public Atari Lynx hardware documentation (Epyx/Atari Lynx Hardware Reference,
//! Bastian Schick's Lynx documentation, and `cc65` `asminc/lynx.inc`).

use forge_state::{StateIo, Stateful};

use crate::cart::Cartridge;

/// Native Atari Lynx LCD width in pixels.
pub const SCREEN_WIDTH: usize = 160;
/// Native Atari Lynx LCD height in pixels.
pub const SCREEN_HEIGHT: usize = 102;
/// Master clock frequency (16 MHz).
pub const MASTER_CLOCK_HZ: u64 = 16_000_000;
/// Output audio sample rate in Hz (48 kHz stereo).
pub const AUDIO_RATE_HZ: u64 = 48_000;

/// Prescaler bit shift (`period = 1 << (clock_source + 4)`) for timer clock sources `0..=6` (`1..=64 µs`).
const PRESCALER_SHIFT_BASE: u32 = 4;

/// One Mikey hardware timer (`TIMER0`..`TIMER7`, `$FD00–$FD1F`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Timer {
    /// Reload value (`TIMxBKUP`).
    pub backup: u8,
    /// Control A (`ENABLE_INT`, `ENABLE_RELOAD`, `ENABLE_COUNT`, clock source).
    pub control_a: u8,
    /// Current down-counter (`TIMxCNT`).
    pub count: u8,
    /// Control B (`TIMER_DONE`, `LAST_CLOCK`, `BORROW_IN`, `BORROW_OUT`).
    pub control_b: u8,
    /// Master-clock prescaler accumulator.
    pub accum: u32,
    /// Set once a non-reloading timer has fired at zero, cleared when `count` is written or `RESET_DONE` is strobed.
    pub one_shot_done: bool,
}

impl Timer {
    #[inline]
    fn clock_source(&self) -> u8 {
        self.control_a & 0x07
    }

    #[inline]
    fn enabled(&self) -> bool {
        self.control_a & 0x08 != 0
    }

    #[inline]
    fn reload_enabled(&self) -> bool {
        self.control_a & 0x10 != 0
    }

    #[inline]
    fn irq_enabled(&self) -> bool {
        self.control_a & 0x80 != 0
    }

    #[inline]
    fn is_linked(&self) -> bool {
        self.clock_source() == 7
    }

    /// Applies one clock pulse to this timer. Returns `true` if a borrow-out occurred.
    fn clock(&mut self) -> bool {
        if !self.enabled() {
            return false;
        }
        self.control_b &= !0x03; // clear BORROW_IN and BORROW_OUT
        if self.count == 0 {
            if self.reload_enabled() {
                let was_done = self.control_b & 0x08 != 0;
                self.count = self.backup;
                if self.backup == 0 && was_done {
                    return false;
                }
            } else {
                if self.one_shot_done {
                    return false;
                }
                self.one_shot_done = true;
            }
            self.control_b |= 0x09; // TIMER_DONE | BORROW_OUT
            true
        } else {
            self.count -= 1;
            self.one_shot_done = false;
            false
        }
    }

    /// Returns master ticks until this unlinked timer's next borrow-out, or `u32::MAX` if inactive.
    #[inline]
    fn ticks_to_borrow(&self) -> u32 {
        if !self.enabled() || self.is_linked() {
            return u32::MAX;
        }
        if self.count == 0 {
            if self.reload_enabled() {
                if self.backup == 0 && (self.control_b & 0x08 != 0) {
                    return u32::MAX;
                }
            } else if self.one_shot_done {
                return u32::MAX;
            }
        }
        let shift = u32::from(self.clock_source()) + PRESCALER_SHIFT_BASE;
        ((u32::from(self.count) + 1) << shift).saturating_sub(self.accum).max(1)
    }

    /// Advances an unlinked timer by `ticks` 16 MHz cycles. Returns number of borrow-outs.
    #[inline]
    fn step(&mut self, ticks: u32) -> u32 {
        if !self.enabled() || self.is_linked() {
            return 0;
        }
        let shift = u32::from(self.clock_source()) + PRESCALER_SHIFT_BASE;
        let period = 1u32 << shift;
        let total = self.accum + ticks;
        if total < period {
            self.accum = total;
            return 0;
        }
        // Fast O(1) path when all prescaler pulses stay above zero (no borrow-out).
        let clocks = total >> shift;
        if clocks <= u32::from(self.count) {
            self.accum = total & (period - 1);
            self.count -= clocks as u8;
            self.control_b &= !0x03;
            self.one_shot_done = false;
            return 0;
        }
        self.accum = total;
        let mut borrows = 0;
        while self.accum >= period {
            self.accum -= period;
            if self.clock() {
                borrows += 1;
            }
        }
        borrows
    }
}

impl Stateful for Timer {
    fn state(&mut self, io: &mut StateIo) {
        self.backup.state(io);
        self.control_a.state(io);
        self.count.state(io);
        self.control_b.state(io);
        self.accum.state(io);
        self.one_shot_done.state(io);
    }
}

/// One Mikey polynomial LFSR audio channel (`AUDIO0`..`AUDIO3`, `$FD20–$FD3F`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AudioChannel {
    /// Signed 8-bit volume (`AUDxVOL`).
    pub volume: i8,
    /// Feedback tap bits (`AUDxFEED`: bits 0..5 -> taps 0..5, bits 6..7 -> taps 10..11).
    pub feedback: u8,
    /// Current signed 8-bit output sample (`AUDxOUT`).
    pub output: i8,
    /// 12-bit LFSR shift register (`AUDxSHIFT` low 8 bits + `AUDxCTLB[7:4]` high 4 bits).
    pub shift: u16,
    /// Timer reload value (`AUDxBKUP`).
    pub backup: u8,
    /// Control A (`FEEDBACK_7`, `RESET_DONE`, `ENABLE_INTEGRATE`, `ENABLE_RELOAD`, `ENABLE_COUNT`, clk).
    pub control_a: u8,
    /// Current down-counter (`AUDxCNT`).
    pub count: u8,
    /// Control B low nibble (`TIMER_DONE`, `LAST_CLOCK`, `BORROW_IN`, `BORROW_OUT`).
    pub control_b: u8,
    /// Prescaler accumulator.
    pub accum: u32,
}

impl AudioChannel {
    #[inline]
    fn clock_source(&self) -> u8 {
        self.control_a & 0x07
    }

    #[inline]
    fn enabled(&self) -> bool {
        self.control_a & 0x08 != 0
    }

    #[inline]
    fn reload_enabled(&self) -> bool {
        self.control_a & 0x10 != 0
    }

    #[inline]
    fn integrate(&self) -> bool {
        self.control_a & 0x20 != 0
    }

    #[inline]
    fn is_linked(&self) -> bool {
        self.clock_source() == 7
    }

    #[inline]
    fn tap_mask(&self) -> u16 {
        let low = u16::from(self.feedback & 0x3F);
        let bit7 = u16::from(self.control_a & 0x80);
        let high = u16::from(self.feedback & 0xC0) << 4;
        low | bit7 | high
    }

    /// Clocks the audio timer once. Returns `true` on borrow-out.
    fn clock(&mut self) -> bool {
        if !self.enabled() {
            return false;
        }
        self.control_b &= !0x03;
        if self.count == 0 {
            let was_done = self.control_b & 0x08 != 0;
            if self.reload_enabled() {
                self.count = self.backup;
                if self.backup == 0 && was_done {
                    return false;
                }
            } else if was_done {
                return false;
            }
            self.control_b |= 0x09;
            self.clock_lfsr();
            true
        } else {
            self.count -= 1;
            false
        }
    }

    fn clock_lfsr(&mut self) {
        let taps = self.tap_mask();
        let parity = ((self.shift & taps).count_ones() & 1) as u16;
        let next_bit = parity ^ 1;
        self.shift = ((self.shift << 1) | next_bit) & 0x0FFF;

        if self.integrate() {
            if next_bit != 0 {
                self.output = self.output.saturating_add(self.volume);
            } else {
                self.output = self.output.saturating_sub(self.volume);
            }
        } else if next_bit != 0 {
            self.output = self.volume;
        } else {
            self.output = self.volume.saturating_neg();
        }
    }

    /// Returns master ticks until this unlinked audio channel's next borrow-out, or `u32::MAX`.
    #[inline]
    fn ticks_to_borrow(&self) -> u32 {
        if !self.enabled() || self.is_linked() {
            return u32::MAX;
        }
        if self.count == 0
            && (self.control_b & 0x08 != 0)
            && (!self.reload_enabled() || self.backup == 0)
        {
            return u32::MAX;
        }
        let shift = u32::from(self.clock_source()) + PRESCALER_SHIFT_BASE;
        ((u32::from(self.count) + 1) << shift).saturating_sub(self.accum).max(1)
    }

    #[inline]
    fn step(&mut self, ticks: u32) -> u32 {
        if !self.enabled() || self.is_linked() {
            return 0;
        }
        let shift = u32::from(self.clock_source()) + PRESCALER_SHIFT_BASE;
        let period = 1u32 << shift;
        let total = self.accum + ticks;
        if total < period {
            self.accum = total;
            return 0;
        }
        // Fast O(1) path when all prescaler pulses stay above zero (no borrow-out).
        let clocks = total >> shift;
        if clocks <= u32::from(self.count) {
            self.accum = total & (period - 1);
            self.count -= clocks as u8;
            self.control_b &= !0x03;
            return 0;
        }
        self.accum = total;
        let mut borrows = 0;
        while self.accum >= period {
            self.accum -= period;
            if self.clock() {
                borrows += 1;
            }
        }
        borrows
    }
}

impl Stateful for AudioChannel {
    fn state(&mut self, io: &mut StateIo) {
        let mut vol = self.volume as u8;
        vol.state(io);
        self.volume = vol as i8;
        self.feedback.state(io);
        let mut out = self.output as u8;
        out.state(io);
        self.output = out as i8;
        self.shift.state(io);
        self.backup.state(io);
        self.control_a.state(io);
        self.count.state(io);
        self.control_b.state(io);
        self.accum.state(io);
    }
}

/// Complete Mikey state.
#[derive(Clone, Debug)]
pub struct Mikey {
    /// Timers 0..7 (`$FD00–$FD1F`).
    pub timers: [Timer; 8],
    /// Audio channels 0..3 (`$FD20–$FD3F`).
    pub audio: [AudioChannel; 4],
    /// Stereo attenuation registers (`ATTENREG0..3`, `$FD40–$FD43`).
    pub atten: [u8; 4],
    /// Stereo panning enable (`MPAN`, `$FD44`).
    pub mpan: u8,
    /// Stereo channel disable mask (`MSTEREO`, `$FD50`).
    pub mstereo: u8,
    /// Pending interrupt bits (`INTSET`/`INTRST`, `$FD80–$FD81`).
    pub irq_pending: u8,
    /// `SYSCTL1` (`$FD87`): bit 1 = power on, bit 0 = cart addr strobe.
    pub sysctl1: u8,
    /// `IODIR` (`$FD8A`).
    pub iodir: u8,
    /// `IODAT` (`$FD8B`).
    pub iodat: u8,
    /// `SERCTL` (`$FD8C`) write control bits.
    pub serctl: u8,
    /// `SERDAT` (`$FD8D`) TX/RX buffer.
    pub serdat_rx: u8,
    /// Pending TX byte being shifted out on Timer 4.
    pub ser_tx_pending: bool,
    /// Remaining Timer 4 ticks to finish shifting the 11-bit ComLynx UART frame.
    pub ser_tx_ticks: u8,
    /// TX byte waiting to finish shifting.
    pub ser_tx_byte: u8,
    /// RX byte ready flag (`RXRDY`).
    pub ser_rx_ready: bool,
    /// Received 9th / parity bit (`PARBIT`, bit 0 of `SERCTL` read).
    pub ser_rx_parbit: bool,
    /// `DISPCTL` (`$FD92`).
    pub dispctl: u8,
    /// `PBKUP` (`$FD93`).
    pub pbkup: u8,
    /// `DISPADR` (`$FD94–$FD95`).
    pub dispadr: u16,
    /// Latched video DMA address for the current frame.
    pub video_dma_addr: u16,
    /// Palette green nibbles (`$FDA0–$FDAF`).
    pub pal_green: [u8; 16],
    /// Palette blue/red nibbles (`$FDB0–$FDBF`).
    pub pal_bluered: [u8; 16],
    /// Pre-expanded RGBA8 palette lookup (`[r, g, b, 255]`).
    pub pal_rgba: [[u8; 4]; 16],
    /// `MAPCTL` (`$FFF9`).
    pub mapctl: u8,
    /// CPU sleep flag set by writing `CPUSLEEP` (`$FD91`).
    pub cpu_sleep: bool,
    /// Set to `true` when Timer 2 completes a frame.
    pub frame_complete: bool,
    /// RGBA8 framebuffer (`160 * 102 * 4` bytes).
    pub framebuffer: Vec<u8>,
    /// Fractional accumulator for 48 kHz audio resampling (`num = 48_000`, `den = 16_000_000`).
    pub audio_phase: u64,
    /// Cached instantaneous mixed stereo output `(left, right)` before DC blocking.
    audio_cur_l: i16,
    audio_cur_r: i16,
    /// Tick-weighted box-filter accumulators over the current 48 kHz output sample window.
    audio_sum_l: i64,
    audio_sum_r: i64,
    audio_ticks: u32,
    /// Derived flag: true if `(audio_cur_l, audio_cur_r)` changed while `audio_ticks > 0`
    /// in the current 48 kHz sample window (not serialized; conservative `true` on load if mid-window).
    audio_mix_varied: bool,
    /// Fixed-point (8 fractional bits) first-order DC-blocking high-pass filter state (~15 Hz).
    dc_l: i32,
    dc_r: i32,
    /// Interleaved stereo `i16` samples generated during the current frame.
    pub audio_samples: Vec<i16>,
    /// Count of Timer 2 frames rendered (for diagnostics).
    pub frame_count: u64,
    /// Bitmask of enabled, unlinked timers (`0..8`) for fast scheduling.
    active_timers: u8,
    /// Bitmask of enabled, unlinked audio channels (`0..4`) for fast scheduling.
    active_audio: u8,
}

impl Default for Mikey {
    fn default() -> Self {
        Self::new()
    }
}

impl Mikey {
    /// Creates a freshly powered-on Mikey.
    #[must_use]
    pub fn new() -> Self {
        let mut m = Self {
            timers: std::array::from_fn(|_| Timer::default()),
            audio: std::array::from_fn(|_| AudioChannel::default()),
            atten: [0xFF; 4],
            mpan: 0,
            mstereo: 0,
            irq_pending: 0,
            sysctl1: 0,
            iodir: 0,
            iodat: 0,
            serctl: 0,
            serdat_rx: 0,
            ser_tx_pending: false,
            ser_tx_ticks: 0,
            ser_tx_byte: 0,
            ser_rx_ready: false,
            ser_rx_parbit: false,
            dispctl: 0x0D, // color, 4-bit, DMA enabled
            pbkup: 0x29,
            dispadr: 0x0000,
            video_dma_addr: 0x0000,
            pal_green: [0; 16],
            pal_bluered: [0; 16],
            pal_rgba: [[0, 0, 0, 255]; 16],
            mapctl: 0x00,
            cpu_sleep: false,
            frame_complete: false,
            framebuffer: vec![0u8; SCREEN_WIDTH * SCREEN_HEIGHT * 4],
            audio_phase: 0,
            audio_cur_l: 0,
            audio_cur_r: 0,
            audio_sum_l: 0,
            audio_sum_r: 0,
            audio_ticks: 0,
            audio_mix_varied: false,
            dc_l: 0,
            dc_r: 0,
            audio_samples: Vec::with_capacity(2048),
            frame_count: 0,
            active_timers: 0,
            active_audio: 0,
        };
        m.reset_post_boot();
        m
    }

    /// Initializes Mikey registers to standard post-boot defaults (60 Hz LCD timers,
    /// Mikey/Suzy mapped, palette cleared, stereo enabled).
    pub fn reset_post_boot(&mut self) {
        self.timers = std::array::from_fn(|_| Timer::default());
        self.audio = std::array::from_fn(|_| AudioChannel::default());
        self.atten = [0xFF; 4];
        self.mpan = 0x00;
        self.mstereo = 0x00;
        self.irq_pending = 0x00;
        self.sysctl1 = 0x02; // POWERON
        self.iodir = 0x1A;
        self.iodat = 0x0B;
        self.serctl = 0x04;
        self.serdat_rx = 0;
        self.ser_tx_pending = false;
        self.ser_tx_ticks = 0;
        self.ser_tx_byte = 0;
        self.ser_rx_ready = false;
        self.ser_rx_parbit = false;
        self.dispctl = 0x0D;
        self.pbkup = 0x29;
        self.dispadr = 0x0000;
        self.video_dma_addr = 0x0000;
        self.pal_green = [0; 16];
        self.pal_bluered = [0; 16];
        self.rebuild_palette();
        self.mapctl = 0x00;
        self.cpu_sleep = false;
        self.frame_complete = false;
        self.framebuffer.fill(0);
        for px in self.framebuffer.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        self.audio_phase = 0;
        self.audio_cur_l = 0;
        self.audio_cur_r = 0;
        self.audio_sum_l = 0;
        self.audio_sum_r = 0;
        self.audio_ticks = 0;
        self.audio_mix_varied = false;
        self.dc_l = 0;
        self.dc_r = 0;
        self.audio_samples.clear();
        self.frame_count = 0;

        // Default 60 Hz display timers (159 us HBlank, 105 lines VBlank) so games that do not
        // reprogram Timer 0 / Timer 2 immediately still generate scanlines and VBlank.
        self.timers[0] = Timer {
            backup: 0x9E,    // 158 -> 159 us per line
            control_a: 0x18, // ENABLE_RELOAD | ENABLE_COUNT, 1 us
            count: 0x9E,
            control_b: 0,
            accum: 0,
            one_shot_done: false,
        };
        self.timers[2] = Timer {
            backup: 0x68,    // 104 -> 105 lines per frame
            control_a: 0x1F, // ENABLE_RELOAD | ENABLE_COUNT, linked to Timer 0
            count: 0x68,
            control_b: 0,
            accum: 0,
            one_shot_done: false,
        };
        self.rebuild_active_masks();
    }

    #[inline]
    fn rebuild_active_masks(&mut self) {
        let mut tm = 0u8;
        for (i, t) in self.timers.iter().enumerate() {
            if t.enabled() && !t.is_linked() {
                tm |= 1 << i;
            }
        }
        let mut am = 0u8;
        for (i, ch) in self.audio.iter().enumerate() {
            if ch.enabled() && !ch.is_linked() {
                am |= 1 << i;
            }
        }
        self.active_timers = tm;
        self.active_audio = am;
    }

    /// Returns the minimum number of 16 MHz master ticks until the next Mikey event
    /// (any active timer/audio borrow-out or the next 48 kHz audio sample boundary).
    /// Always returns at least `1`.
    #[inline]
    #[must_use]
    pub fn next_event_ticks(&self) -> u32 {
        let rem_phase = MASTER_CLOCK_HZ.saturating_sub(self.audio_phase) as u32;
        let mut min_ticks = rem_phase.div_ceil(AUDIO_RATE_HZ as u32);
        let mut tm = self.active_timers;
        while tm != 0 {
            let i = tm.trailing_zeros() as usize;
            tm &= tm - 1;
            let d = self.timers[i].ticks_to_borrow();
            if d < min_ticks {
                min_ticks = d;
            }
        }
        let mut am = self.active_audio;
        while am != 0 {
            let i = am.trailing_zeros() as usize;
            am &= am - 1;
            let d = self.audio[i].ticks_to_borrow();
            if d < min_ticks {
                min_ticks = d;
            }
        }
        min_ticks.max(1)
    }

    /// Returns a conservative lower bound on 16 MHz master ticks before `irq_pending` could
    /// become non-zero or `frame_complete` could become `true`. May return early, never late.
    #[must_use]
    pub fn ticks_until_irq_or_frame(&self) -> u32 {
        if self.irq_pending != 0 || self.frame_complete {
            return 0;
        }
        // If Timer 1 is linked to Audio 3, be conservative and do not skip across audio chains.
        if self.timers[1].enabled() && self.timers[1].is_linked() {
            return 0;
        }

        let mut limit = u32::MAX;

        // Timer 0 (HBlank) -> Timer 2 (VBlank) -> Timer 4 (UART).
        let t0 = &self.timers[0];
        if t0.enabled() && !t0.is_linked() {
            let t0_first = t0.ticks_to_borrow();
            if t0.irq_enabled() {
                limit = limit.min(t0_first);
            } else {
                let t2 = &self.timers[2];
                if t2.enabled() && t2.is_linked() {
                    if t2.count == 0 || !t0.reload_enabled() || t0.backup == 0 {
                        limit = limit.min(t0_first);
                    } else {
                        let line_ticks = (u32::from(t0.backup) + 1)
                            << (u32::from(t0.clock_source()) + PRESCALER_SHIFT_BASE);
                        let t2_ticks =
                            t0_first.saturating_add(u32::from(t2.count).saturating_mul(line_ticks));
                        limit = limit.min(t2_ticks);
                    }
                }
            }
        }

        // Timer 2 (unlinked).
        if self.timers[2].enabled() && !self.timers[2].is_linked() {
            limit = limit.min(self.timers[2].ticks_to_borrow());
        }

        // Timer 4 (unlinked UART / serial IRQ).
        if self.timers[4].enabled()
            && !self.timers[4].is_linked()
            && (self.timers[4].irq_enabled() || self.ser_tx_pending)
        {
            limit = limit.min(self.timers[4].ticks_to_borrow());
        }

        // Timer 6 (standalone).
        if self.timers[6].enabled() && !self.timers[6].is_linked() && self.timers[6].irq_enabled() {
            limit = limit.min(self.timers[6].ticks_to_borrow());
        }

        // Odd timer chain (Timer 1 -> 3 -> 5 -> 7): if any timer in the chain has IRQ enabled,
        // stop at the earliest active unlinked borrow in that chain.
        let odd_irq = self.timers[1].irq_enabled()
            || self.timers[3].irq_enabled()
            || self.timers[5].irq_enabled()
            || self.timers[7].irq_enabled();
        if odd_irq {
            for &i in &[1usize, 3, 5, 7] {
                if self.timers[i].enabled() && !self.timers[i].is_linked() {
                    limit = limit.min(self.timers[i].ticks_to_borrow());
                }
            }
        }

        limit
    }

    /// Advances Mikey by `total_ticks` (a multiple of 4) by stepping from event to event on exact
    /// 4-tick boundaries, producing bit-for-bit identical output to stepping 4 ticks at a time.
    pub fn advance_cpu_ticks(&mut self, mut total_ticks: u32, ram: &[u8; 0x10000]) {
        while total_ticks > 0 {
            let ev = (self.next_event_ticks().saturating_add(3)) & !3;
            let step = total_ticks.min(ev.max(4));
            self.step_cpu_batch(step, ram);
            total_ticks -= step;
        }
    }

    /// Whether `/IRQ` is currently asserted to the 65SC02.
    #[inline]
    #[must_use]
    pub const fn irq(&self) -> bool {
        self.irq_pending != 0
    }

    /// Reads a Mikey register (`$FD00–$FDFF`).
    pub fn read(&mut self, addr: u16, cart: &Cartridge) -> u8 {
        match addr & 0xFF {
            // Timers 0..7
            0x00..=0x1F => {
                let idx = usize::from((addr & 0x1F) >> 2);
                let t = &self.timers[idx];
                match addr & 3 {
                    0 => t.backup,
                    1 => t.control_a & !0x40,
                    2 => t.count,
                    _ => t.control_b,
                }
            }
            // Audio channels 0..3
            0x20..=0x3F => {
                let idx = usize::from((addr - 0xFD20) >> 3);
                let ch = &self.audio[idx];
                match addr & 7 {
                    0 => ch.volume as u8,
                    1 => ch.feedback,
                    2 => ch.output as u8,
                    3 => (ch.shift & 0xFF) as u8,
                    4 => ch.backup,
                    5 => ch.control_a & !0x40,
                    6 => ch.count,
                    _ => (((ch.shift >> 8) as u8) << 4) | (ch.control_b & 0x0F),
                }
            }
            0x40..=0x43 => self.atten[usize::from(addr & 3)],
            0x44 => self.mpan,
            0x50 => self.mstereo,
            0x80 | 0x81 => self.irq_pending,
            0x84 | 0x85 => 0x00, // MAGRDY0 / MAGRDY1
            0x86 => {
                // AUDIN read (bit 4 of IODAT / EEPROM DO when present)
                if cart.eeprom.present() {
                    if cart.eeprom.output() { 0x80 } else { 0x00 }
                } else if self.iodat & 0x10 != 0 {
                    0x80
                } else {
                    0x00
                }
            }
            0x87 => self.sysctl1,
            0x88 => 0x01, // MIKEYHREV
            0x89 => 0x01, // MIKEYSREV
            0x8A => self.iodir,
            0x8B => {
                // IODAT read: bits configured as outputs return latched `iodat`;
                // inputs reflect external pins (`NOEXP` bit 2 = 1 no cable, `EXTERNAL_POWER` bit 0 = 1).
                let mut ext = 0x05u8; // EXTERNAL_POWER | NOEXP
                if cart.eeprom.present() && cart.eeprom.output() {
                    ext |= 0x10;
                }
                (self.iodat & self.iodir) | (ext & !self.iodir)
            }
            0x8C => {
                // SERCTL read: TXRDY (0x80) | RXRDY (0x40) | TXEMPTY (0x20) | RXBRK (0x02) | PARBIT (0x01)
                let mut status = 0u8;
                if !self.ser_tx_pending {
                    status |= 0xA0; // TXRDY | TXEMPTY
                }
                if self.ser_rx_ready {
                    status |= 0x40; // RXRDY
                }
                if self.serctl & 0x02 != 0 {
                    status |= 0x02; // TXBRK echoes on single-wire bus as RXBRK
                }
                if self.ser_rx_parbit {
                    status |= 0x01; // PARBIT
                }
                status
            }
            0x8D => {
                self.ser_rx_ready = false;
                self.serdat_rx
            }
            0x92 => self.dispctl,
            0x93 => self.pbkup,
            0x94 => self.dispadr as u8,
            0x95 => (self.dispadr >> 8) as u8,
            0xA0..=0xAF => self.pal_green[usize::from(addr & 0x0F)],
            0xB0..=0xBF => self.pal_bluered[usize::from(addr & 0x0F)],
            _ => 0xFF,
        }
    }

    /// Writes a Mikey register (`$FD00–$FDFF`).
    pub fn write(&mut self, addr: u16, value: u8, cart: &mut Cartridge) {
        match addr & 0xFF {
            // Timers 0..7
            0x00..=0x1F => {
                let idx = usize::from((addr & 0x1F) >> 2);
                let t = &mut self.timers[idx];
                match addr & 3 {
                    0 => t.backup = value,
                    1 => {
                        if value & 0x40 != 0 {
                            t.control_b &= !0x08; // RESET_DONE
                            t.one_shot_done = false;
                        }
                        t.control_a = value & !0x40;
                        if t.enabled() && !t.is_linked() {
                            self.active_timers |= 1 << idx;
                        } else {
                            self.active_timers &= !(1 << idx);
                        }
                    }
                    2 => {
                        t.count = value;
                        t.accum = 0;
                        t.one_shot_done = false;
                    }
                    _ => {
                        t.control_b = value & 0x0F;
                        if value & 0x08 == 0 {
                            t.one_shot_done = false;
                        }
                    }
                }
            }
            // Audio channels 0..3
            0x20..=0x3F => {
                let idx = usize::from((addr - 0xFD20) >> 3);
                let ch = &mut self.audio[idx];
                match addr & 7 {
                    0 => ch.volume = value as i8,
                    1 => ch.feedback = value,
                    2 => {
                        ch.output = value as i8;
                        self.update_audio_mix();
                    }
                    3 => ch.shift = (ch.shift & 0x0F00) | u16::from(value),
                    4 => ch.backup = value,
                    5 => {
                        if value & 0x40 != 0 {
                            ch.control_b &= !0x08; // RESET_DONE
                        }
                        ch.control_a = value & !0x40;
                        if ch.enabled() && !ch.is_linked() {
                            self.active_audio |= 1 << idx;
                        } else {
                            self.active_audio &= !(1 << idx);
                        }
                    }
                    6 => {
                        ch.count = value;
                        ch.accum = 0;
                    }
                    _ => {
                        ch.shift = (ch.shift & 0x00FF) | (u16::from(value >> 4) << 8);
                        ch.control_b = value & 0x0F;
                    }
                }
            }
            0x40..=0x43 => {
                self.atten[usize::from(addr & 3)] = value;
                self.update_audio_mix();
            }
            0x44 => {
                self.mpan = value;
                self.update_audio_mix();
            }
            0x50 => {
                self.mstereo = value;
                self.update_audio_mix();
            }
            0x80 => self.irq_pending &= !value,
            0x81 => self.irq_pending |= value,
            0x87 => {
                self.sysctl1 = value;
                let strobe = value & 0x01 != 0;
                let data = self.iodat & 0x02 != 0;
                cart.write_strobe(strobe, data);
                if cart.eeprom.present() {
                    let audin = self.iodat & 0x10 != 0;
                    cart.eeprom.update(strobe, false, audin);
                }
            }
            0x8A => {
                self.iodir = value;
                if self.iodir & 0x10 != 0 {
                    cart.set_audin(self.iodat & 0x10 != 0);
                }
            }
            0x8B => {
                self.iodat = value;
                if self.iodir & 0x10 != 0 {
                    cart.set_audin(value & 0x10 != 0);
                }
            }
            0x8C => {
                self.serctl = value;
                if value & 0x08 != 0 {
                    // RESETERR
                    self.ser_rx_ready = false;
                }
                if (value & 0x80 != 0 && !self.ser_tx_pending)
                    || (value & 0x40 != 0 && self.ser_rx_ready)
                {
                    self.irq_pending |= 1 << 4;
                }
            }
            0x8D => {
                self.ser_tx_byte = value;
                self.ser_tx_pending = true;
                self.ser_tx_ticks = 88; // 11 bits * 8 Timer 4 clocks per bit
            }
            0x90 => {
                // SDONEACK: acknowledges Suzy completion.
            }
            0x91 => {
                // CPUSLEEP: wakes on Suzy completion or interrupt.
                self.cpu_sleep = true;
            }
            0x92 => self.dispctl = value,
            0x93 => self.pbkup = value,
            0x94 => self.dispadr = (self.dispadr & 0xFF00) | u16::from(value),
            0x95 => self.dispadr = (self.dispadr & 0x00FF) | (u16::from(value) << 8),
            0xA0..=0xAF => {
                let i = usize::from(addr & 0x0F);
                self.pal_green[i] = value & 0x0F;
                self.update_palette_entry(i);
            }
            0xB0..=0xBF => {
                let i = usize::from(addr & 0x0F);
                self.pal_bluered[i] = value;
                self.update_palette_entry(i);
            }
            _ => {}
        }
    }

    fn update_palette_entry(&mut self, i: usize) {
        let g = (self.pal_green[i] & 0x0F) * 17;
        let b = ((self.pal_bluered[i] >> 4) & 0x0F) * 17;
        let r = (self.pal_bluered[i] & 0x0F) * 17;
        self.pal_rgba[i] = [r, g, b, 255];
    }

    fn rebuild_palette(&mut self) {
        for i in 0..16 {
            self.update_palette_entry(i);
        }
    }

    /// Advances Mikey timers, video scanout, UART, and audio sampling by `ticks` 16 MHz cycles.
    pub fn step(&mut self, ticks: u32, ram: &[u8; 0x10000]) {
        self.step_inner(ticks, ticks, ram);
    }

    /// Advances Mikey by a batched sequence of 4-tick CPU bus cycles (`ticks` is a multiple of 4,
    /// with no timer/audio borrow or 48 kHz sample boundary strictly before the final 4-tick cycle).
    /// Produces bit-for-bit identical output to calling `step(4, ram)` `ticks / 4` times.
    pub fn step_cpu_batch(&mut self, ticks: u32, ram: &[u8; 0x10000]) {
        self.step_inner(ticks, 4, ram);
    }

    fn step_inner(&mut self, ticks: u32, final_slice: u32, ram: &[u8; 0x10000]) {
        let old_l = self.audio_cur_l;
        let old_r = self.audio_cur_r;

        // 1. Step enabled, unlinked timers 0..7 and audio channels 0..3.
        let mut timer_borrows = [0u32; 8];
        let mut any_timer_borrow = false;
        let mut tm = self.active_timers;
        while tm != 0 {
            let i = tm.trailing_zeros() as usize;
            tm &= tm - 1;
            let b = self.timers[i].step(ticks);
            if b > 0 {
                timer_borrows[i] = b;
                any_timer_borrow = true;
            }
        }
        let mut audio_borrows = [0u32; 4];
        let mut audio_changed = false;
        let mut am = self.active_audio;
        while am != 0 {
            let i = am.trailing_zeros() as usize;
            am &= am - 1;
            let b = self.audio[i].step(ticks);
            if b > 0 {
                audio_borrows[i] = b;
                audio_changed = true;
            }
        }

        if any_timer_borrow || audio_changed {
            // Video chain: Timer 0 -> Timer 2 -> Timer 4 (UART).
            let t0_borrows = timer_borrows[0];
            if t0_borrows > 0 {
                if self.timers[0].irq_enabled() {
                    self.irq_pending |= 1 << 0;
                }
                for _ in 0..t0_borrows {
                    self.on_hblank(ram);
                    if self.timers[2].is_linked() && self.timers[2].clock() {
                        timer_borrows[2] += 1;
                    }
                }
            }

            let t2_borrows = timer_borrows[2];
            if t2_borrows > 0 {
                if self.timers[2].irq_enabled() {
                    self.irq_pending |= 1 << 2;
                }
                for _ in 0..t2_borrows {
                    self.frame_complete = true;
                    self.frame_count = self.frame_count.wrapping_add(1);
                    if self.timers[4].is_linked() && self.timers[4].clock() {
                        timer_borrows[4] += 1;
                    }
                }
            }

            if timer_borrows[4] > 0 {
                if self.timers[4].irq_enabled() {
                    self.irq_pending |= 1 << 4;
                }
                self.step_uart(timer_borrows[4]);
            }

            // General/audio chain: Timer 1 -> Timer 3 -> Timer 5 -> Timer 7 -> Aud 0..3.
            if timer_borrows[1] > 0 {
                if self.timers[1].irq_enabled() {
                    self.irq_pending |= 1 << 1;
                }
                for _ in 0..timer_borrows[1] {
                    if self.timers[3].is_linked() && self.timers[3].clock() {
                        timer_borrows[3] += 1;
                    }
                }
            }
            if timer_borrows[3] > 0 {
                if self.timers[3].irq_enabled() {
                    self.irq_pending |= 1 << 3;
                }
                for _ in 0..timer_borrows[3] {
                    if self.timers[5].is_linked() && self.timers[5].clock() {
                        timer_borrows[5] += 1;
                    }
                }
            }
            if timer_borrows[5] > 0 {
                if self.timers[5].irq_enabled() {
                    self.irq_pending |= 1 << 5;
                }
                for _ in 0..timer_borrows[5] {
                    if self.timers[7].is_linked() && self.timers[7].clock() {
                        timer_borrows[7] += 1;
                    }
                }
            }
            if timer_borrows[6] > 0 && self.timers[6].irq_enabled() {
                self.irq_pending |= 1 << 6;
            }
            if timer_borrows[7] > 0 {
                if self.timers[7].irq_enabled() {
                    self.irq_pending |= 1 << 7;
                }
                for _ in 0..timer_borrows[7] {
                    if self.audio[0].is_linked() && self.audio[0].clock() {
                        audio_borrows[0] += 1;
                        audio_changed = true;
                    }
                }
            }
            for i in 0..3 {
                if audio_borrows[i] > 0 {
                    for _ in 0..audio_borrows[i] {
                        if self.audio[i + 1].is_linked() && self.audio[i + 1].clock() {
                            audio_borrows[i + 1] += 1;
                            audio_changed = true;
                        }
                    }
                }
            }
            if audio_changed {
                self.update_audio_mix();
            }
            if audio_borrows[3] > 0 && self.timers[1].is_linked() {
                for _ in 0..audio_borrows[3] {
                    if self.timers[1].clock() && self.timers[1].irq_enabled() {
                        self.irq_pending |= 1 << 1;
                    }
                }
            }
        }

        // Wake CPU from CPUSLEEP if any interrupt is pending.
        if self.irq_pending != 0 {
            self.cpu_sleep = false;
        }

        // 2. Box-filter average and DC-block stereo audio at 48 kHz.
        if audio_changed && ticks > final_slice {
            if old_l != self.audio_cur_l || old_r != self.audio_cur_r {
                self.audio_mix_varied = true;
            }
            let pre = i64::from(ticks - final_slice);
            let post = i64::from(final_slice);
            self.audio_sum_l += i64::from(old_l) * pre + i64::from(self.audio_cur_l) * post;
            self.audio_sum_r += i64::from(old_r) * pre + i64::from(self.audio_cur_r) * post;
        } else {
            let t = i64::from(ticks);
            self.audio_sum_l += i64::from(self.audio_cur_l) * t;
            self.audio_sum_r += i64::from(self.audio_cur_r) * t;
        }
        self.audio_ticks += ticks;

        self.audio_phase += u64::from(ticks) * AUDIO_RATE_HZ;
        while self.audio_phase >= MASTER_CLOCK_HZ {
            self.audio_phase -= MASTER_CLOCK_HZ;
            let (avg_l, avg_r) = if self.audio_mix_varied && self.audio_ticks > 0 {
                let d = i64::from(self.audio_ticks);
                ((self.audio_sum_l / d) as i32, (self.audio_sum_r / d) as i32)
            } else {
                debug_assert!(
                    self.audio_ticks == 0
                        || (self.audio_sum_l
                            == i64::from(self.audio_cur_l) * i64::from(self.audio_ticks)
                            && self.audio_sum_r
                                == i64::from(self.audio_cur_r) * i64::from(self.audio_ticks))
                );
                (i32::from(self.audio_cur_l), i32::from(self.audio_cur_r))
            };
            self.audio_sum_l = 0;
            self.audio_sum_r = 0;
            self.audio_ticks = 0;
            self.audio_mix_varied = false;

            // Deterministic integer 1st-order DC-blocking high-pass (~15 Hz cutoff at 48 kHz),
            // modeling the analog coupling capacitor on the Lynx speaker/headphone output.
            self.dc_l += ((avg_l << 8) - self.dc_l) >> 9;
            self.dc_r += ((avg_r << 8) - self.dc_r) >> 9;
            let out_l = (avg_l - (self.dc_l >> 8)).clamp(-32768, 32767) as i16;
            let out_r = (avg_r - (self.dc_r >> 8)).clamp(-32768, 32767) as i16;
            self.audio_samples.push(out_l);
            self.audio_samples.push(out_r);
        }
    }

    fn step_uart(&mut self, t4_borrows: u32) {
        if self.ser_tx_pending {
            let dec = t4_borrows.min(u32::from(self.ser_tx_ticks)) as u8;
            self.ser_tx_ticks -= dec;
            if self.ser_tx_ticks == 0 {
                self.ser_tx_pending = false;
                // ComLynx is a single-wire shared bus: transmitted bytes echo to RX.
                self.serdat_rx = self.ser_tx_byte;
                self.ser_rx_ready = true;
                // Compute transmitted 9th/parity bit per PAREN (bit 4) and PAREVEN (bit 0).
                self.ser_rx_parbit = if self.serctl & 0x10 != 0 {
                    let ones_odd = (self.ser_tx_byte.count_ones() & 1) != 0;
                    if self.serctl & 0x01 != 0 { ones_odd } else { !ones_odd }
                } else {
                    self.serctl & 0x01 != 0
                };
                if self.serctl & 0xC0 != 0 {
                    // TXINTEN | RXINTEN trigger Timer 4 (Serial) interrupt.
                    self.irq_pending |= 1 << 4;
                }
            }
        }
    }

    /// Renders one scanline of the 160×102 LCD when Timer 0 underflows.
    fn on_hblank(&mut self, ram: &[u8; 0x10000]) {
        let t2_count = usize::from(self.timers[2].count);
        // Lines 104..102 are VBlank; latch DISPADR on line 102 right before visible scanout.
        if t2_count >= SCREEN_HEIGHT {
            if t2_count == SCREEN_HEIGHT {
                self.video_dma_addr = self.dispadr & 0xFFFC;
            }
            return;
        }

        let row = (SCREEN_HEIGHT - 1) - t2_count;
        let row_out = row * SCREEN_WIDTH * 4;
        let dst_row = self.framebuffer[row_out..row_out + SCREEN_WIDTH * 4].as_chunks_mut::<4>().0;
        // Epyx Lynx Hardware Manual: DISPCTL ($FD92) bit 0 = DMA_ENABLE, bit 1 = DISP_FLIP,
        // bit 2 = 4-bit color, bit 3 = color.
        let dma_enabled = self.dispctl & 0x01 != 0;
        if !dma_enabled {
            dst_row.fill([0, 0, 0, 255]);
            return;
        }

        let pal = &self.pal_rgba;
        let dst_pairs = dst_row.as_chunks_mut::<2>().0;
        let flipped = self.dispctl & 0x02 != 0;
        if !flipped {
            let start = usize::from(self.video_dma_addr);
            if start <= 0x10000 - 80 {
                let src = &ram[start..start + 80];
                for (pair, &byte) in dst_pairs.iter_mut().zip(src.iter()) {
                    pair[0] = pal[usize::from(byte >> 4)];
                    pair[1] = pal[usize::from(byte & 0x0F)];
                }
                self.video_dma_addr = self.video_dma_addr.wrapping_add(80);
            } else {
                let mut addr = self.video_dma_addr;
                for pair in dst_pairs {
                    let byte = ram[usize::from(addr)];
                    addr = addr.wrapping_add(1);
                    pair[0] = pal[usize::from(byte >> 4)];
                    pair[1] = pal[usize::from(byte & 0x0F)];
                }
                self.video_dma_addr = addr;
            }
        } else {
            // Flipped 180° mode: scan backward from latched DISPADR | 3, low nibble first.
            let addr0 =
                if row == 0 { (self.dispadr & 0xFFFC) | 0x0003 } else { self.video_dma_addr };
            let start = usize::from(addr0);
            if start >= 79 {
                let src = &ram[start - 79..=start];
                for (pair, &byte) in dst_pairs.iter_mut().zip(src.iter().rev()) {
                    pair[0] = pal[usize::from(byte & 0x0F)];
                    pair[1] = pal[usize::from(byte >> 4)];
                }
                self.video_dma_addr = addr0.wrapping_sub(80);
            } else {
                let mut addr = addr0;
                for pair in dst_pairs {
                    let byte = ram[usize::from(addr)];
                    addr = addr.wrapping_sub(1);
                    pair[0] = pal[usize::from(byte & 0x0F)];
                    pair[1] = pal[usize::from(byte >> 4)];
                }
                self.video_dma_addr = addr;
            }
        }
    }

    #[inline]
    fn update_audio_mix(&mut self) {
        let (l, r) = self.mix_stereo();
        if self.audio_ticks > 0 && (l != self.audio_cur_l || r != self.audio_cur_r) {
            self.audio_mix_varied = true;
        }
        self.audio_cur_l = l;
        self.audio_cur_r = r;
    }

    fn mix_stereo(&self) -> (i16, i16) {
        let mut left: i32 = 0;
        let mut right: i32 = 0;
        for (i, ch) in self.audio.iter().enumerate() {
            let sample = i32::from(ch.output);
            if self.mstereo & (0x10 << i) == 0 {
                let scale =
                    if self.mpan & (0x10 << i) != 0 { i32::from(self.atten[i] >> 4) } else { 15 };
                left += sample * scale;
            }
            if self.mstereo & (0x01 << i) == 0 {
                let scale =
                    if self.mpan & (0x01 << i) != 0 { i32::from(self.atten[i] & 0x0F) } else { 15 };
                right += sample * scale;
            }
        }
        // Max magnitude across 4 channels = 4 * 128 * 15 = 7680; *4 -> +/-30720.
        ((left * 4).clamp(-32768, 32767) as i16, (right * 4).clamp(-32768, 32767) as i16)
    }
}

impl Stateful for Mikey {
    fn state(&mut self, io: &mut StateIo) {
        io.section(*b"MIKY", 1, |io, _| {
            for t in &mut self.timers {
                t.state(io);
            }
            for ch in &mut self.audio {
                ch.state(io);
            }
            io.bytes(&mut self.atten);
            self.mpan.state(io);
            self.mstereo.state(io);
            self.irq_pending.state(io);
            self.sysctl1.state(io);
            self.iodir.state(io);
            self.iodat.state(io);
            self.serctl.state(io);
            self.serdat_rx.state(io);
            self.ser_tx_pending.state(io);
            self.ser_tx_ticks.state(io);
            self.ser_tx_byte.state(io);
            self.ser_rx_ready.state(io);
            self.ser_rx_parbit.state(io);
            self.dispctl.state(io);
            self.pbkup.state(io);
            self.dispadr.state(io);
            self.video_dma_addr.state(io);
            io.bytes(&mut self.pal_green);
            io.bytes(&mut self.pal_bluered);
            self.mapctl.state(io);
            self.cpu_sleep.state(io);
            self.frame_complete.state(io);
            self.audio_phase.state(io);
            let mut sum_l = self.audio_sum_l as u64;
            sum_l.state(io);
            self.audio_sum_l = sum_l as i64;
            let mut sum_r = self.audio_sum_r as u64;
            sum_r.state(io);
            self.audio_sum_r = sum_r as i64;
            self.audio_ticks.state(io);
            let mut dc_l = self.dc_l as u32;
            dc_l.state(io);
            self.dc_l = dc_l as i32;
            let mut dc_r = self.dc_r as u32;
            dc_r.state(io);
            self.dc_r = dc_r as i32;
            self.frame_count.state(io);
            if io.loading() {
                self.rebuild_palette();
                self.update_audio_mix();
                self.rebuild_active_masks();
                self.audio_mix_varied = self.audio_ticks > 0;
            }
        });
    }
}
