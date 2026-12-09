# Mikey (`$FD00–$FDFF`)

Mikey contains the 4 MHz **65SC02** CPU core, **8 chainable down-counting timers**, **4 polynomial
LFSR audio channels** with Lynx II stereo attenuation, the **160×102 4bpp LCD scanout controller**,
the **interrupt latch**, the **general I/O port**, and the **ComLynx UART**.

## Register map (`$FD00–$FDFF`)

| Address | Name | Access | Purpose |
|---|---|---|---|
| `$FD00–$FD1F` | `TIM0..7` (4 bytes each) | R/W | `+0` `BKUP`, `+1` `CTLA`, `+2` `CNT`, `+3` `CTLB` |
| `$FD20–$FD3F` | `AUD0..3` (8 bytes each) | R/W | `+0` `VOL`, `+1` `FEED`, `+2` `OUT`, `+3` `SHIFT_LO`, `+4` `BKUP`, `+5` `CTLA`, `+6` `CNT`, `+7` `MISC` (`SHIFT_HI` + `CTLB`) |
| `$FD40–$FD43` | `ATTENREG0..3` | R/W | Lynx II stereo attenuation (high nibble left, low nibble right) |
| `$FD44` | `MPAN` | R/W | Lynx II attenuation enable (bits 7–4 left ch 3..0, bits 3–0 right ch 3..0) |
| `$FD50` | `MSTEREO` | R/W | Lynx II stereo channel disables (active-high: bits 7–4 left, bits 3–0 right) |
| `$FD80` | `INTRST` | R/W | Read: `irq_pending`; Write: clears matching 1-bits in `irq_pending` |
| `$FD81` | `INTSET` | R/W | Read: `irq_pending`; Write: sets matching 1-bits in `irq_pending` |
| `$FD84–$FD85` | `MAGRDY0..1` | R | Always `0x00` (magnetic tape interface not fitted) |
| `$FD86` | `AUDIN` | R | Bit 7 reflects `EEPROM DO` (when fitted) or `IODAT` bit 4 |
| `$FD87` | `SYSCTL1` | R/W | Bit 0: `CART_ADDR_STROBE` (clocks cart shift register and EEPROM `CS`) |
| `$FD88–$FD89` | `MIKEYHREV` / `MIKEYSREV` | R | Hardware/software revision (`0x01` / `0x01`) |
| `$FD8A` | `IODIR` | R/W | GPIO direction mask (`1` = output, `0` = input) |
| `$FD8B` | `IODAT` | R/W | GPIO latch; inputs reflect `NOEXP` (bit 2), `EXTERNAL_POWER` (bit 0), and `EEPROM DO` (bit 4) |
| `$FD8C` | `SERCTL` | R/W | ComLynx UART control & status (`TXRDY`, `RXRDY`, `TXEMPTY`, `RXBRK`, `PARBIT`) |
| `$FD8D` | `SERDAT` | R/W | ComLynx UART transmit / receive byte |
| `$FD90` | `SDONEACK` | W | Acknowledges Suzy sprite completion |
| `$FD91` | `CPUSLEEP` | W | Halts CPU until Suzy completes or an IRQ wakes it |
| `$FD92` | `DISPCTL` | R/W | LCD DMA enable (bit 0) and 180° display flip (bit 1) |
| `$FD93` | `PBKUP` | R/W | Magic P-count backup register (stored) |
| `$FD94–$FD95` | `DISPADR` | R/W | 16-bit RAM base address for LCD scanout |
| `$FDA0–$FDAF` | `GREEN0..F` | R/W | Palette entries 0–15 green nibble (`bits 3..0`) |
| `$FDB0–$FDBF` | `BLUERED0..F` | R/W | Palette entries 0–15 blue (`bits 7..4`) and red (`bits 3..0`) |

## Timers and linking

Each of Timers 0–7 (`$FD00–$FD1F`) has an 8-bit `count` and `backup`. `CTLA` (`+1`) controls:

- Bits `2..0`: clock source — `0..=6` select prescalers `1, 2, 4, 8, 16, 32, 64 µs`
  (`16, 32, 64, 128, 256, 512, 1024` ticks of the 16 MHz master clock); `7` selects **linked** mode
  (clocked by the previous timer's borrow-out).
- Bit `3`: `ENABLE_COUNT`; Bit `4`: `ENABLE_RELOAD`; Bit `6` (write-only): `RESET_DONE`;
  Bit `7`: `INT_ENABLE` (sets `irq_pending |= 1 << idx` on borrow-out).

Borrow-out linking follows two hardware chains (plus standalone `Timer 6`):

- **Video / serial chain:** `Timer 0 (HBlank)` → `Timer 2 (VBlank)` → `Timer 4 (UART)`.
- **Audio / general chain:** `Timer 1` → `Timer 3` → `Timer 5` → `Timer 7` → `Audio 0` → `Audio 1` → `Audio 2` → `Audio 3` → `Timer 1`.
- **Standalone:** `Timer 6`.

## LCD scanout and palette

On each `Timer 0` (HBlank) borrow-out:

1. If `Timer 2` (VBlank) count is `101` down to `0` (`102` active lines), Mikey scans line
   `y = 101 - timer2.count` (or `timer2.count` when `DISPCTL` bit 1 flips the display 180°).
2. At the start of active video (`y == 0`), Mikey latches `DISPADR` (`$FD94–$FD95`, masked to
   `$FFFC`). Each active line reads 80 bytes (`160` 4-bit pixels, high nibble first unless flipped)
   from RAM and expands each 4-bit color index through the live 16-entry 12-bit RGB palette
   (`nibble * 17` → `0..=255`).
3. Because palette lookups happen per scanline, mid-frame HBlank IRQ palette swaps work cleanly.
4. When `Timer 2` borrows out and reloads (after 3 vblank lines, 105 lines total), Mikey sets
   `frame_complete = true`, ending `Lynx::run_frame`.

## Audio

Channels 0–3 (`$FD20–$FD3F`) each run a down-counter (same 1–64 µs prescalers or linked chain)
driving a **12-bit LFSR** (`shift`):

- Feedback taps come from `AUDxFEED` (`+1`, bits 0–5 and 10–11) plus `AUDxCTLA` bit 7 (tap 7).
  The XOR parity is inverted and shifted into bit 0.
- **Standard mode** (`AUDxCTLA` bit 5 = `0`): output is `+volume` when shifted-out bit is `1` and
  `-volume` when `0`.
- **Integrate mode** (`AUDxCTLA` bit 5 = `1`): `output` saturates up or down by `volume` on each
  shift step (used for triangle/sawtooth/envelope waveforms).
- **Direct PCM:** writing `AUDxOUT` (`+2`) directly updates the channel output (used for sampled
  speech and drums).
- **Lynx II stereo:** `MSTEREO` (`$FD50`, active-high disable bits) mutes individual channels per
  ear; `MPAN` (`$FD44`) enables per-ear 4-bit scaling from `ATTENREG0..3` (`$FD40–$FD43`).
- **Downsampling & DC filter:** Per-channel stereo mixes are cached and box-filter averaged by
  exact 16 MHz tick weights over each 48 kHz sample window, then passed through a deterministic
  first-order integer DC-blocking high-pass filter (~15 Hz cutoff).

## ComLynx UART

Writing `SERDAT` (`$FD8D`) starts an 11-bit transmission timed by `88` `Timer 4` borrow-outs
(`11` bits × `8` clocks). Because the Lynx ComLynx cable is a single-wire open-collector bus,
transmitted bytes echo back into `SERDAT` (`RXRDY` set) and `TXBRK` echoes as `RXBRK`, allowing
single-player and serial-self-test games to complete UART checks. Multi-instance console linking is
not yet implemented.

## Sources and guesses

- **Sources:** Epyx / Atari Lynx hardware docs, Bastian Schick (`42Bastian`) notes, `cc65`
  `lynx.inc`, and *Lynx II Production Test Program* verification of `MSTEREO` polarity.
- **Guesses / simplifications:** Scanline DMA renders all 160 pixels atomically on `Timer 0`
  borrow-out rather than dot-by-dot; `PBKUP` (`$FD93`) is stored without altering scanline timing;
  audio uses an ideal box filter + integer ~15 Hz DC blocker rather than an analog output stage.
