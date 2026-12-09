# Architecture

`lynxemu` separates the pure hardware core (`crates/lynxemu-core`) from all front ends (`apps/`).
All core crates forbid `unsafe` code (`#![forbid(unsafe_code)]`) and perform no file, window, or
audio device I/O.

## Crates and Apps

- `crates/lynxemu-core`: pure Atari Lynx hardware core (`Lynx`, `Mikey`, `Suzy`, `Cartridge`,
  `Eeprom`, HLE `boot`, and `lab` SHA-1 identification). Uses `forge-6502` (`Variant::Cmos65sc02`)
  and `forge-state` for versioned savestates.
- `apps/lynxemu`: standalone desktop/Android app, `--core` protocol, and C API via `forge-app`.
- `apps/lynxemu-libretro`: libretro core via `forge-libretro` (`forge_libretro::export!`).
- `apps/lynxemu-wasm`: WebAssembly core via `forge-wasm` (`forge_wasm::export!`).
- `apps/lynxemu-lab`: unattended compatibility sweep lab via `forge-sweep`.
- `apps/lynxemu-dev`: headless developer tool (`run`, `core`, `verify`, `reload`, `shot`).

## Clock and Scheduling

- **Master clock:** 16 MHz (`16_000_000 Hz`).
- **65SC02 CPU:** 4 MHz (4 master ticks per bus cycle). Plain RAM accesses (`$0000–$FBFF`) batch
  ticks until the earliest Mikey event (active timer/audio borrow-out or 48 kHz sample boundary) or
  any `$FC00–$FFFF` register access, producing bit-exact state, video, and audio. Instruction fetches
  in `$0200–$FBFD` use `forge-6502`'s `Bus::program` / `read_known`, and idle polling loops are
  skipped ahead with `Cpu::waiting` / `Cpu::pass_waits` up to the earliest possible IRQ or frame
  boundary.
- **Suzy sprite engine:** Triggered synchronously on `SPRGO` (`$FC91`) when `SUZYBUSEN` (`$FC90`)
  is enabled; uses a buffered `u32` MSB-first bit reader, vertical off-screen line skipping,
  transparent-span skipping, and specialized video-only / colliding `NORMAL` pixel loops, and
  accounts for approximate Suzy bus-hold cycles (`pending_ticks`) before resuming CPU execution or
  waking `CPUSLEEP`.
- **Savestates:** Every component serializes plain data into versioned `forge-state` sections
  (`LYNX`, `6502`, `MIKY`, `SUZY`, `CART`, `EEPR`).
