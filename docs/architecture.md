# Architecture

How `lynxemu` is put together, and how its parts run and talk to each other.
[The hardware](hw/README.md) has a page for each part of the Atari Lynx.

## Crates and apps

| Crate / App | What it is |
|---|---|
| `forge-6502` (in `forge`) | Shared 6502 / CMOS 65SC02 processor core (`Variant::Cmos65sc02`), exact to each bus cycle. Knows no console. |
| `crates/lynxemu-core` | Pure Atari Lynx hardware core (`Lynx`, `Mikey`, `Suzy`, `Cartridge`, `Eeprom`, HLE `boot`, `input`, and `lab` SHA-1 identification). `#![forbid(unsafe_code)]`, no file/window/audio I/O. |
| `apps/lynxemu` | Standalone desktop and Android app, `--core` protocol, and C API through `forge-app`. |
| `apps/lynxemu-libretro` | Libretro core through `forge-libretro` (`forge_libretro::export!`). |
| `apps/lynxemu-wasm` | WebAssembly core (`wasm32-unknown-unknown`) through `forge-wasm` (`forge_wasm::export!`). |
| `apps/lynxemu-lab` | Unattended compatibility sweep and playtest lab through `forge-sweep`. |
| `apps/lynxemu-dev` | Headless developer tool (`run`, `core`, `verify`, `reload`, `shot`, `wav`, `diag`, `trace`, `dump`, `inspect`). |

`lynxemu-core` takes one `Input` struct per frame and produces a 160×102 RGBA8 framebuffer,
interleaved 48 kHz stereo `i16` samples, optional EEPROM save bytes, and `forge-state` savestates.
The same ROM, input sequence, and settings produce bit-identical output on every machine.

## Clocks and timing

One 16 MHz master clock (`MASTER_CLOCK_HZ = 16_000_000`) drives the whole system:

| Unit | 16 MHz master ticks | Rate / Notes |
|---|---:|---|
| 65SC02 bus cycle | 4 | 4.00 MHz |
| Timer prescaler `0` (1 µs) | 16 | 1.00 MHz (prescalers `0..=6` span `16..=1024` ticks, 1–64 µs) |
| Standard scanline (`Timer 0` backup `158`) | 2,544 | `159 × 16` ticks (159 µs per line) |
| Standard frame (`105` lines: `102` active + `3` vblank) | 267,120 | `~59.90 Hz` (`16_000_000 / (16 × 159 × 105)`) |
| 48 kHz audio sample | `16_000_000 / 48_000` (`333.33…`) | Exact rational accumulator (`tick_rem += ticks * 48_000`) |

All elapsed time is counted in integer 16 MHz ticks (`Lynx::master_ticks`).

## A frame

`Lynx::run_frame(input)` runs until Mikey's `Timer 2` completes a vertical refresh
(`mikey.frame_complete == true`), guarded by a safety cap of `550_000` master ticks (~2 frames) in
case a game temporarily stops Timer 0 or Timer 2:

1. Latch `suzy.input = input` for the frame, clear `mikey.audio_samples`, and clear
   `mikey.frame_complete`.
2. Loop while `!frame_complete` and within `MAX_FRAME_TICKS`:
   - If `mikey.cpu_sleep` is set (`CPUSLEEP` `$FD91`), flush pending Mikey ticks; if Suzy has
     remaining `pending_ticks`, advance Mikey in chunks of up to 64 ticks until either Suzy finishes
     or a Mikey IRQ wakes the CPU.
   - If boot ROM is mapped (`MAPCTL` bit 2 = 0) and `PC` is `$FE00` or `$FE4A`, dispatch the HLE
     boot trap ([Built-in HLE boot loader](hw/boot.md)).
   - If the CPU jumped backward to a polling loop with no IRQ pending, attempt `Cpu::waiting` /
     `Cpu::pass_waits` to skip whole idle passes up to the next IRQ or frame boundary.
   - Step one 65SC02 instruction via `cpu.step(&mut bus)`.
3. Flush any remaining `pending_ticks` into Mikey so video and audio end cleanly at the exact final
   cycle.
4. The front end reads `write_picture_rgba(rotation, dst)` (rotating 90° CCW/CW if active) and
   `audio()`.

## How the parts talk

| Between | Where they meet | What passes |
|---|---|---|
| 65SC02 and RAM | `$0000–$FFFF` (filtered by `MAPCTL` `$FFF9` above `$FBFF`) | 64 KiB shared RAM (`$0000–$FBFF` always RAM; `$FC00–$FFFF` overlaid by Suzy, Mikey, boot ROM, vectors) |
| 65SC02 and Mikey | `$FD00–$FDFF` (`MAPCTL` bit 1 = 0) and `/IRQ` | Timers, audio, LCD control & palette, IRQ latch, GPIO (`IODIR`/`IODAT`/`SYSCTL1`), UART, `CPUSLEEP` |
| 65SC02 and Suzy | `$FC00–$FCFF` (`MAPCTL` bit 0 = 0) | Math registers, SCB sprite registers, `SUZYBUSEN`, `SPRGO`, `SPRSYS`, joypad, switches, `RCART0`/`RCART1` |
| Suzy and RAM | Direct bus access during `SPRGO` (`$FC91`) | Reads SCB headers and sprite bitstreams; writes 4bpp framebuffer (`VIDBAS`) and collision buffer (`COLLBAS`) + `COLLOFF` |
| Mikey LCD and RAM | Direct bus read on each active `Timer 0` underflow | Reads 80 bytes (160 × 4-bit pixels) from `DISPADR` into the 160×102 RGBA8 framebuffer via the live 16-entry palette |
| Mikey / Suzy and Cartridge | `SYSCTL1` bit 0 (`CART_ADDR_STROBE`), `IODAT` bit 1 (`DATA`) & bit 4 (`AUDIN`), `RCART0`/`RCART1` (`$FCB2`/`$FCB3`) | Shift-register block selection, sequential ROM byte reads, and Microwire EEPROM CS/CLK/DI/DO |

### Who holds up whom

- **Suzy holds the CPU via `CPUSLEEP`.** Writing `SPRGO` (`$FC91`) with `SUZYBUSEN` (`$FC90`) bit 0
  set runs `Suzy::paint_sprites` synchronously and stores an approximate cycle cost in
  `suzy.pending_ticks`. When the game writes `CPUSLEEP` (`$FD91`), the CPU halts until
  `suzy.pending_ticks` drains to zero or a Mikey IRQ fires.
- **Mikey LCD DMA** does not currently charge extra wait cycles against the 65SC02.

### Interrupts

- **`/IRQ`** is level-sensitive and asserted whenever `mikey.irq_pending != 0`. Any timer with
  `control_a` bit 7 (`INT_ENABLE`) sets its bit (`1 << idx`) in `irq_pending` on borrow-out; UART
  TX/RX conditions set bit 4 (`1 << 4`). Games acknowledge interrupts by writing matching 1-bits to
  `INTRST` (`$FD80`).
- **`/NMI`** is not wired to any Lynx peripheral (the vector at `$FFFA–$FFFB` is still mapped via
  `MAPCTL` bit 3).

## What runs late, and why nothing can see it

- **Mikey timers, audio, and LCD scanout** run lazily in batches across plain RAM accesses
  (`$0000–$FBFF`). `LynxBus` tracks `next_event`: the minimum ticks until any enabled unlinked timer
  or audio channel can borrow out, or until the next 48 kHz sample boundary. Any `$FC00–$FFFF`
  register read/write or reaching `next_event` flushes Mikey first, so no register read, IRQ edge,
  scanline palette change, or audio sample can observe the batching ([Performance](performance.md)).
- **Idle wait loops** skip whole passes only up to `ticks_until_irq_or_frame() - 1`, leaving the
  final pass before any IRQ or frame end to execute instruction-by-instruction.

## Savestates

Savestates use forge's versioned `forge-state` format. Saving and loading happens cleanly at any
frame boundary, and `Lynx::load_state` decodes into a clone before swapping so a corrupt state never
mutates the running console.

| Section | Version | Contents |
|---|---:|---|
| `LYNX` | 1 | Wrapper containing `6502`, 64 KiB `ram`, `MIKY`, `SUZY`, `CART`, `rom_access_count`, `master_ticks` |
| `6502` | (forge) | `forge-6502` registers, flags, pending interrupts, and variant |
| `MIKY` | 1 | All 8 timers, 4 audio channels, stereo/attenuation registers, IRQ latch, GPIO/UART state, LCD registers/palette, audio/DC filter accumulators |
| `SUZY` | 1 | All sprite/math registers, pen palette, `SPRSYS` flags, `pending_ticks`, and `scbs_drawn` |
| `CART` | 1 | Shift register, intra-block counter, strobe/AUDIN levels, and nested `EEPR` section |
| `EEPR` | 1 | Microwire EEPROM data array and serial protocol state |

Not stored in savestates: the current frame's latched `Input`, the transient `audio_samples` output
buffer, and the read-only ROM data (the game must already be loaded).
