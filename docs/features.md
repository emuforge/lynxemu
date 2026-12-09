# Features

## Hardware

| Feature | State |
|---|---|
| Mikey 65SC02 CPU (`forge-6502`, `Variant::Cmos65sc02`) | Implemented |
| 64 KiB RAM and `MAPCTL` (`$FFF9`) memory mapping | Implemented |
| 8 chainable Mikey timers (`$FD00–$FD1F`) and IRQ controller (`$FD80–$FD81`) | Implemented |
| 4-channel LFSR polynomial audio + Lynx II stereo panning & attenuation (48 kHz stereo) | Implemented |
| 160×102 4bpp 4096-color LCD with per-scanline palette, `DISP_FLIP`, and portrait rotation | Implemented |
| Suzy hardware 16×16 multiply (signed/unsigned + accumulate) and 32÷16 divide | Implemented |
| Suzy SCB sprite blitter (literal & packed/RLE, 1–4 bpp, scaling, stretch, tilt, 4 quadrants, all 8 types, collision depository, `EVER_ON`) | Implemented |
| `.lnx`, `.lyx`, `.o` (BLL) and `.zip` loading with `BANK0`/`BANK1`/`AUDIN` bankswitching | Implemented |
| Built-in HLE stage-0 cartridge boot loader (no external BIOS file needed) | Implemented |
| Microwire serial EEPROM (`93C46`, `93C56`, `93C66`, `93C76`, `93C86`) | Implemented |
| ComLynx UART single-wire TX/RX echo | Implemented (multi-instance link planned) |

## Base (forge)

- Standalone window, fullscreen, VSync, aspect ratio, integer scaling, screenshots, `forge-menu`,
  ten savestate slots, rewind/fast-forward, standard button mapping, `--core`, C API, libretro,
  and WebAssembly core via `forge`.
- Screen rotation setting (`Auto` from `.lnx` header or portrait payload SHA-1 metadata for
  headerless `.lyx` dumps, `Landscape`, `Left 90° CCW`, `Right 90° CW`) with matching automatic
  D-pad rotation.
