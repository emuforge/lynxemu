# Architecture

How lynxemu is structured, how its chips keep time, what order work runs in every frame, how Mikey
and Suzy interact, and how the core connects to front ends. [The hardware](hw/README.md) has a
dedicated page for each Atari Lynx subsystem.

## Crates and apps

| Crate / App | Layer | Role |
|---|---|---|
| `forge-6502` (in `forge`) | CPU | Shared 6502 / CMOS 65SC02 core (`Variant::Cmos65sc02`), bus-cycle timed, `forge-state` section `6502` |
| `crates/lynxemu-core` | Machine | Pure Atari Lynx hardware core (`Lynx`, `Mikey`, `Suzy`, `Cartridge`, `Eeprom`, HLE `boot`, `input`, and `lab` SHA-1 identification). `#![forbid(unsafe_code)]`, zero file/window/audio I/O |
| `apps/lynxemu` | Front end | Standalone desktop/mobile app (`forge-app`), `--control`, `--core`, core settings, default-built `lcd` (`forge-extra-lcd`) and `refresh` extras, and `CORE` export |
| `apps/lynxemu-libretro` | Core ABI | Dual-export `cdylib` (`forge-libretro` `retro_*` + `forge-c` v0.2 `emuforge_*`) with embedded Atari Lynx controller SVG/layout, icon, and header-stripped payload SHA-1 identification |
| `apps/lynxemu-wasm` | Web | Zero-import `wasm32-unknown-unknown` core (`forge-wasm` over `lynxemu::CORE`) |
| `apps/lynxemu-lab` | QA | Unattended compatibility sweep and playtest lab (`forge-sweep`) with `games.tsv` catalog |
| `apps/lynxemu-dev` | Dev | Headless developer CLI (`run`, `core`, `verify`, `reload`, `shot`, `wav`, `diag`, `trace`, `dump`, `audio-scan`, `inspect`) |

`lynxemu-core` takes one `Input` struct per frame and produces a `160x102` RGBA8 framebuffer,
interleaved 48 kHz stereo `i16` samples, optional Microwire EEPROM save bytes, and `forge-state`
savestates. The same ROM, input sequence, and settings produce bit-identical output on every host.

## Clocks and timing

One 16 MHz master clock (`MASTER_CLOCK_HZ = 16,000,000`) drives the entire handheld:

| Unit | 16 MHz master ticks | Rate / Notes |
|---|---:|---|
| 65SC02 bus cycle | 4 | 4.000 MHz |
| Timer prescaler `0` (1 us) | 16 | 1.000 MHz (prescalers `0..=6` span `16..=1024` ticks, 1 to 64 us) |
| Standard scanline (`Timer 0` backup `158`) | 2,544 | `159 x 16` ticks (159 us per line) |
| Standard frame (`105` lines: `102` active + `3` vblank) | 267,120 | `~59.90 Hz` (`16,000,000 / (16 x 159 x 105)`); games can reprogram `Timer 0` / `Timer 2` (for example 75 Hz) |
| 48 kHz audio sample | `16,000,000 / 48,000` (`333.33...`) | Exact rational accumulator (`tick_rem += ticks * 48,000`) |

All elapsed time is counted in integer 16 MHz ticks (`Lynx::master_ticks`).

## Frame execution order

`Lynx::run_frame(input)` runs until Mikey's `Timer 2` completes a vertical refresh
(`mikey.frame_complete == true`), guarded by a safety cap of `550,000` master ticks (~2 frames) in
case a game temporarily stops Timer 0 or Timer 2:

1. Latch `suzy.input = input` for the frame, clear `mikey.audio_samples`, and clear
   `mikey.frame_complete`.
2. Loop while `!frame_complete` and within `MAX_FRAME_TICKS`:
   - If `mikey.cpu_sleep` is set (`CPUSLEEP` `$FD91`), flush pending Mikey ticks; if Suzy has
     remaining `pending_ticks`, advance Mikey in chunks of up to 64 ticks until either Suzy
     finishes or a Mikey IRQ wakes the CPU.
   - If boot ROM is mapped (`MAPCTL` bit 2 = 0) and `PC` is `$FE00` or `$FE4A`, dispatch the HLE
     boot trap ([Built-in HLE boot loader](hw/boot.md)).
   - If the CPU jumped backward to a polling loop with no IRQ pending, attempt `Cpu::waiting` /
     `Cpu::pass_waits` to skip whole idle passes up to the next IRQ or frame boundary.
   - Step one 65SC02 instruction via `cpu.step(&mut bus)`.
3. Flush any remaining `pending_ticks` into Mikey (`bus.flush_mikey()`) so video and audio end
   cleanly at the exact final cycle.
4. The front end calls `write_picture_rgba(rotation, dst)` (rotating 90 degrees CCW/CW or 180
   degrees if active, then applying optional `forge-extra-lcd` ghosting and color correction) and
   reads `audio()` (optionally downmixed to Mono or filtered by the audio low-pass filter).

## Subsystem interaction matrix

| Pair | Where they meet | What passes |
|---|---|---|
| 65SC02 <-> RAM | `$0000..$FFFF` (filtered by `MAPCTL` `$FFF9` above `$FBFF`) | 64 KiB shared RAM (`$0000..$FBFF` always RAM; `$FC00..$FFFF` overlaid by Suzy, Mikey, boot ROM, vectors) |
| 65SC02 <-> Mikey | `$FD00..$FDFF` (`MAPCTL` bit 1 = 0) and `/IRQ` | 8 timers, 4 audio channels, LCD control and 16-entry palette, IRQ latch, GPIO (`IODIR`/`IODAT`/`SYSCTL1`), ComLynx UART, `CPUSLEEP` |
| 65SC02 <-> Suzy | `$FC00..$FCFF` (`MAPCTL` bit 0 = 0) | Math registers, SCB sprite registers, `SUZYBUSEN`, `SPRGO`, `SPRSYS`, joypad, switches, `RCART0`/`RCART1` |
| Suzy <-> RAM | Direct bus access during `SPRGO` (`$FC91`) | Reads SCB headers and sprite bitstreams; writes 4bpp framebuffer (`VIDBAS`) and collision buffer (`COLLBAS`) + `SCBADR + COLLOFF` |
| Mikey LCD <-> RAM | Direct bus read on each active `Timer 0` underflow | Reads 80 bytes (`160` 4-bit pixels) from `DISPADR` into the `160x102` RGBA8 framebuffer through the live 16-entry palette |
| Mikey / Suzy <-> Cartridge & EEPROM | `SYSCTL1` bit 0 (`CART_ADDR_STROBE`), `IODAT` bit 1 (`DATA`) and bit 4 (`AUDIN`), `RCART0`/`RCART1` (`$FCB2`/`$FCB3`) | Shift-register block selection, sequential ROM byte reads, and Microwire EEPROM `CS`/`CLK`/`DI`/`DO` |

### Bus arbitration and interrupts

- **Suzy holds the CPU via `CPUSLEEP`:** Writing `SPRGO` (`$FC91`) with `SUZYBUSEN` (`$FC90`)
  bit 0 set runs `Suzy::paint_sprites` synchronously and stores an approximate cycle cost in
  `suzy.pending_ticks`. When the game writes `CPUSLEEP` (`$FD91`), the CPU halts until
  `suzy.pending_ticks` drains to zero or a Mikey IRQ fires.
- **Mikey LCD DMA** does not currently charge extra wait cycles against the 65SC02.
- **`/IRQ`** is level-sensitive and asserted whenever `mikey.irq_pending != 0`. Any timer with
  `control_a` bit 7 (`INT_ENABLE`) sets its bit (`1 << idx`) in `irq_pending` on borrow-out; UART
  TX/RX conditions set bit 4 (`1 << 4`). Games acknowledge interrupts by writing matching 1-bits to
  `INTRST` (`$FD80`).
- **`/NMI`** is not wired to any Lynx peripheral (the vector at `$FFFA..$FFFB` is still mapped via
  `MAPCTL` bit 3).

## Deferred work and invariants

- **Lazy Mikey batching:** Mikey timers, audio, and LCD scanout run lazily across plain RAM
  accesses (`$0000..$FBFF`). `LynxBus` tracks `next_event`: the minimum ticks until any enabled
  unlinked timer or audio channel can borrow out, or until the next 48 kHz sample boundary. Any
  `$FC00..$FFFF` register touch or reaching `next_event` flushes Mikey first, verified by a
  200-case randomized lazy-vs-eager test in `mikey.rs` ([Performance](performance.md)).
- **Idle wait-loop skipping:** Skips whole passes only up to `ticks_until_irq_or_frame() - 1`,
  executing the final pass before any IRQ or frame end instruction-by-instruction.

## Savestates

Full console state serializes into versioned `forge-state` sections (`LYNX`, `6502`, `MIKY`,
`SUZY`, `CART`, `EEPR`, all version 1) with atomic clone-and-swap loading. See
[Savestates](savestates.md) for the full section table and compatibility rules.
