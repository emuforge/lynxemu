# Mikey (`$FD00–$FDFF`)

Mikey contains the 4 MHz **65SC02** CPU core (`forge-6502` `Variant::Cmos65sc02`), 8 chainable
down-counting timers, 4 polynomial LFSR audio channels with Lynx II stereo attenuation, the
160×102 4bpp LCD scanout controller, the interrupt latch, the general I/O port, and the ComLynx
UART.

## Timers and Linking

Timers 0–7 (`$FD00–$FD1F`) clock from either a 1–64 µs prescaler (`16..=1024` ticks of the 16 MHz
master clock) or borrow-out linking (`source = 7`):

- Video/serial chain: `Timer 0 (HBlank)` → `Timer 2 (VBlank)` → `Timer 4 (UART)`.
- Audio/general chain: `Timer 1` → `Timer 3` → `Timer 5` → `Timer 7` → `Audio 0` → `Audio 1` →
  `Audio 2` → `Audio 3` → `Timer 1`.
- `Timer 6` is standalone.

## LCD and Palette

On each Timer 0 underflow during active lines (`Timer 2` count `101` down to `0`), Mikey scans 80
bytes (160 × 4-bit pixels) from RAM starting at the latched `DISPADR` (`$FD94–$FD95`). Colors are
mapped per scanline through the 16-entry 12-bit RGB palette (`$FDA0–$FDAF` green, `$FDB0–$FDBF`
blue in high nibble and red in low nibble). `DISPCTL` (`$FD92`) bit 0 enables DMA and bit 1 flips
scanout 180°.

## Audio

Channels 0–3 (`$FD20–$FD3F`) step a 12-bit LFSR on timer underflow with taps in `AUDxFEED` (bits
0–5 and 10–11) and `AUDxCTLA` bit 7 (tap 7), supporting both standard bipolar output and integrate
mode (`AUDxCTLA` bit 5), plus direct PCM writes to `AUDxOUT`. Lynx II stereo registers
(`ATTENREG0..3`, `MPAN`, `MSTEREO`) are box-filter averaged over each 48 kHz sample window and
passed through a deterministic integer DC-blocking high-pass filter (~15 Hz cutoff).
