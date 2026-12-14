# Features

lynxemu implements the
[base](https://github.com/emuforge/harness/blob/main/guides/commandments.md#the-base) shared by
emuforge emulators alongside Atari Lynx hardware emulation. **State** is *done*, *started*,
*planned*, or *not for this console* with the reason.

## The base

| Feature | State |
|---|---|
| Standalone app, `--control`, `--core`, dual-export libretro + `forge-c` (`emuforge.h`) | done |
| Zero-import WebAssembly core (`apps/lynxemu-wasm`) | done |
| Boot directly from `.lnx`, `.lyx`, `.o`, or `.zip` without external `lynxboot.img` | done |
| Shared `forge-app` menu overlay: pause, savestates, controls, settings, reset, quit | done |
| Window, fullscreen, automatic aspect ratio (`160:102` / `102:160`), integer scaling, VSync, FPS display, screenshots | done |
| Audio output (48 kHz Lynx II Stereo or Lynx I Mono, optional low-pass filter) and volume control | done |
| Hot-plugged gamepad and keyboard support with remappable controls and auto-rotated D-pad | done |
| Console saves (Microwire serial EEPROM `93C46` through `93C86`) | done |
| Ten savestate slots with thumbnails, `--state` boot, and 64 KiB system RAM inspection hook | done |
| Settings persisted between runs and applied live | done ([Using lynxemu](using.md#settings)) |
| Rewind and fast forward | done |
| 3D picture options, widescreen, rumble, disc speed, CPU choice | not for this console: 2D cartridge handheld with one 65SC02 CPU |

## The console's hardware

| Hardware | State |
|---|---|
| File formats: `.lnx` (64-byte header), `.lyx` (raw dump), `.o` (BLL homebrew), and `.zip` | done ([Cartridges and EEPROM](hw/cartridges.md)) |
| Mikey 65SC02 CPU (`forge-6502` `Variant::Cmos65sc02`) and `MAPCTL` (`$FFF9`) | done ([CPU and memory map](hw/cpu-and-memory.md)) |
| 8 chainable Mikey timers (`$FD00..$FD1F`) and IRQ controller (`$FD80..$FD81`) | done ([Mikey](hw/mikey.md)) |
| `160x102` 4bpp 4,096-color LCD with per-scanline palette, `DISPCTL` 180-degree flip, and live portrait/180-degree rotation | done ([Mikey](hw/mikey.md)) |
| 4-channel LFSR polynomial audio (bipolar, integrate, PCM) + Lynx II stereo panning and attenuation | done ([Mikey](hw/mikey.md)) |
| Suzy hardware 16x16 multiply (signed/unsigned + accumulate) and 32/16 divide | done ([Suzy](hw/suzy.md)) |
| Suzy SCB sprite blitter (literal and packed/RLE, 1 to 4 bpp, scaling, stretch, tilt, 4 quadrants, all 8 types, collision depository, `EVER_ON`) | done ([Suzy](hw/suzy.md)) |
| Joypad, Pause switch, and `SPRSYS.LEFTHAND` D-pad swapping | done ([Suzy](hw/suzy.md#joypad-switches-and-sprsyslefthand)) |
| Cartridge shift-register addressing (`BANK0`, `BANK1`, `AUDIN`) | done ([Cartridges and EEPROM](hw/cartridges.md)) |
| Microwire serial EEPROM (`93C46`, `93C56`, `93C66`, `93C76`, `93C86`, 8-bit and 16-bit modes) | done ([Cartridges and EEPROM](hw/cartridges.md)) |
| Built-in HLE stage-0 cartridge boot loader (no external `lynxboot.img` needed) | done ([Built-in HLE boot loader](hw/boot.md)) |
| ComLynx UART single-wire TX/RX echo | started: single-wire echo done; multi-instance link planned ([Mikey](hw/mikey.md#comlynx-uart)) |

## Extras

[Extras](https://github.com/emuforge/harness/blob/main/guides/commandments.md#extras) are optional
crates and front-end wrappers outside the pure core, built by default in `apps/lynxemu` behind
removable Cargo features:

| Extra | Cargo feature | State |
|---|---|---|
| `LCD Color Correction` (`Off`, `Atari Lynx`) and `LCD Ghosting` (`Off`, `2 Frames`, `3 Frames`, `4 Frames`) via `forge-extra-lcd` | `lcd` | done (zero-cost pass-through when `Off`) |
| `Refresh Rate Override` (`Native`, `60 Hz`, `75 Hz`) | `refresh` | done (presentation pacing override without altering core timing) |
| Custom shaders, cheats | none | planned |
