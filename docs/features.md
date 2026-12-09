# Features

`lynxemu` has the
[base](https://github.com/emuforge/harness/blob/main/guides/commandments.md#the-base)
that every emuforge core has, and emulates the Atari Lynx's hardware. **State** is
*done*, *planned*, or *not for this console* with the reason.

## The base

| Feature | State |
|---|---|
| One binary with standard wrapping: standalone, `--core`, C API, libretro, and WebAssembly | done |
| A game from its file on the command line, and the base's options | done |
| The menu overlay, from forge: pause, savestates, controls, settings, reset, and quit | done |
| Window and fullscreen, aspect ratio (`160:102` / `102:160`), integer scaling, VSync, frame rate on screen, screenshots | done |
| Sound and volume (48 kHz stereo) | done |
| Gamepads and keyboard, plugged in at any time | done |
| Standard button mapping, with every control able to be mapped again | done |
| The console's own saves (Microwire EEPROM) | done |
| Ten savestate slots for each game, with pictures, and starting from a state | done |
| Settings kept between runs, and changed while a game runs (**Screen Rotation**) | done |
| Fast forward, from forge | done |
| Rewind, from forge | planned (waiting on forge) |
| 3D picture options, widescreen, rumble, disc speed, CPU choice | not for this console (2D cartridge handheld with one 65SC02 CPU) |

## The console's hardware

| Hardware | State |
|---|---|
| File formats: `.lnx` (64-byte header), `.lyx` (raw dump), `.o` (BLL homebrew), and `.zip` | done ([Cartridges and EEPROM](hw/cartridges.md)) |
| Mikey 65SC02 CPU (`forge-6502` `Variant::Cmos65sc02`) and `MAPCTL` (`$FFF9`) | done ([CPU and memory map](hw/cpu-and-memory.md)) |
| 8 chainable Mikey timers (`$FD00–$FD1F`) and IRQ controller (`$FD80–$FD81`) | done ([Mikey](hw/mikey.md)) |
| 160×102 4bpp 4096-color LCD with per-scanline palette, `DISPCTL` 180° flip, and portrait rotation | done ([Mikey](hw/mikey.md)) |
| 4-channel LFSR polynomial audio (bipolar, integrate, PCM) + Lynx II stereo panning & attenuation | done ([Mikey](hw/mikey.md)) |
| Suzy hardware 16×16 multiply (signed/unsigned + accumulate) and 32÷16 divide | done ([Suzy](hw/suzy.md)) |
| Suzy SCB sprite blitter (literal & packed/RLE, 1–4 bpp, scaling, stretch, tilt, 4 quadrants, all 8 types, collision depository, `EVER_ON`) | done ([Suzy](hw/suzy.md)) |
| Joypad, Pause switch, and `SPRSYS.LEFTHAND` D-pad swapping | done ([Suzy](hw/suzy.md#joypad-switches-and-sprsyslefthand)) |
| Cartridge shift-register addressing (`BANK0`, `BANK1`, `AUDIN`) | done ([Cartridges and EEPROM](hw/cartridges.md)) |
| Microwire serial EEPROM (`93C46`, `93C56`, `93C66`, `93C76`, `93C86`) | done ([Cartridges and EEPROM](hw/cartridges.md)) |
| Built-in HLE stage-0 cartridge boot loader (no external `lynxboot.img` needed) | done ([Built-in HLE boot loader](hw/boot.md)) |
| ComLynx UART single-wire TX/RX echo | done; multi-instance link planned ([Mikey](hw/mikey.md#comlynx-uart)) |

## Extras

Everything else is an
[extra](https://github.com/emuforge/harness/blob/main/guides/commandments.md#extras):
an optional crate that plugs in. `lynxemu` has no extras yet.
