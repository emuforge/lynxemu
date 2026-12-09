# Status

What works today, and what does not. [Roadmap](../ROADMAP.md) says what comes next. What games do
on lynxemu is in [its compatibility database](https://emuforge.org/emulators/lynxemu/compatibility/),
and not here.

## The console

| Part | State |
|---|---|
| 65SC02 CPU | Implemented in forge's `forge-6502` (`Variant::Cmos65sc02`): all CMOS instructions, addressing modes, fixed indirect-jump page-crossing, BCD flags, and `WAI`/`STP` ([CPU and memory map](hw/cpu-and-memory.md)) |
| Memory map (`MAPCTL` `$FFF9`) | 64 KiB RAM with dynamic Suzy (`$FC00–$FCFF`), Mikey (`$FD00–$FDFF`), boot ROM (`$FE00–$FFF7`), and vector (`$FFFA–$FFFF`) switching ([CPU and memory map](hw/cpu-and-memory.md)) |
| Mikey timers & interrupts | All 8 chainable down-counting timers (`$FD00–$FD1F`), prescalers (1–64 µs), borrow-out linking, and `INTRST`/`INTSET` IRQ latch ([Mikey](hw/mikey.md)) |
| Mikey LCD & palette | 160×102 4bpp scanout driven by Timer 0/Timer 2, per-scanline 16-color 12-bit RGB palette, `DISPCTL` DMA enable and 180° flip ([Mikey](hw/mikey.md)) |
| Mikey audio | 4 polynomial LFSR channels (bipolar, integrate, and direct PCM), Lynx II stereo panning and attenuation, tick-weighted 48 kHz downsampling, and deterministic integer DC-blocking filter ([Mikey](hw/mikey.md)) |
| Suzy math | Hardware 16×16 multiply (signed/unsigned and 32-bit accumulate) and 32÷16 unsigned divide with warning/carry flags ([Suzy](hw/suzy.md)) |
| Suzy sprite engine | SCB list walker, literal and packed/RLE packets (`1–4 bpp`), 8.8 scaling with `STRETCH` and `TILT`, 4-quadrant drawing, all 8 sprite types, collision depository, and `EVER_ON` ([Suzy](hw/suzy.md)) |
| Controls & orientation | Joypad (`$FCB0`), Pause (`$FCB1`), `SPRSYS.LEFTHAND` D-pad swapping, and automatic 90° CCW/CW screen and D-pad rotation ([Suzy](hw/suzy.md#joypad-switches-and-sprsyslefthand)) |
| Cartridges & EEPROM | `.lnx`, `.lyx`, `.o` (BLL), and `.zip` loading; shift-register block addressing (`BANK0`/`BANK1`/`AUDIN`); Microwire `93C46`–`93C86` persistent EEPROM saves ([Cartridges and EEPROM](hw/cartridges.md)) |
| Built-in HLE boot | Stage-0 `c^3 mod N` decryption into `$0200` and `$FE00`/`$FE4A` boot traps with no external `lynxboot.img` file ([Built-in HLE boot loader](hw/boot.md)) |
| ComLynx UART | Single-wire TX/RX echo and break/parity status flags; multi-instance console linking is not implemented yet ([Mikey](hw/mikey.md#comlynx-uart)) |
| Savestates | Full console state in forge's `forge-state` (`LYNX`, `6502`, `MIKY`, `SUZY`, `CART`, `EEPR`, all version 1) ([Architecture](architecture.md#savestates)) |

## The app

The standalone app uses forge's `forge-app`: window, fullscreen, sound, gamepads, keyboard, menu
overlay, ten savestate slots, fast forward, screenshots, and button mapping are forge's
([cores and front ends](https://github.com/emuforge/harness/blob/main/guides/frontends.md)).
It opens `.lnx`, `.lyx`, `.o`, and `.zip` files and defaults to the Lynx's own screen aspect ratio
(`160:102` landscape, `102:160` portrait). Its **Screen Rotation** setting (`Auto`, `Landscape`,
`Left (90° CCW)`, `Right (90° CW)`) applies live without resetting the game.

- `apps/lynxemu-libretro` provides the libretro core through forge's adapter.
- `apps/lynxemu-wasm` provides the WebAssembly core (`wasm32-unknown-unknown`) through forge's adapter.
- `apps/lynxemu-lab` provides the compatibility lab (`list`, `steady`, `sweep`, `vouch`, `pack`, `play`).
- `apps/lynxemu-dev` provides headless developer commands (`run`, `core`, `verify`, `reload`, `shot`, `wav`, `diag`, `trace`).

## Commandments not kept yet

[What every core has to have](https://github.com/emuforge/harness/blob/main/guides/commandments.md),
and what is still missing or not yet verified in full. Take a row out when a test shows that it is
kept.

| | Missing |
|---|---|
| 1, 2 | `--core`, the C API, and the libretro core build in CI, but have not yet been verified end-to-end in an external front end. |
| 3 | Multi-console ComLynx link is not implemented; edge-case Suzy hardware behavior (exact bus-steal cycle counts, `ALGO3`, collision/scaling edge cases) remains to be verified on hardware. |
| 5 | Rewind, which forge does not provide yet. |
| 6 | A unit test does not yet snapshot the exact serialized byte layout of each savestate section version. |
| 8 | Automatic speed standard benchmark target is not in CI yet. |
| 9 | Full scripted desktop UI check (`test-app`), interactive browser check of `lynxemu-wasm`, and a TAS movie suite have not been run yet. |

## Known gaps and guesses

Each guess is marked in the code with what it rests on.

- **Suzy bus timing:** Suzy executes an entire SCB chain synchronously on `SPRGO` (`$FC91`) and
  charges an approximate `pending_ticks` cycle hold (`16` ticks per SCB plus `4` ticks per drawn
  pixel) before releasing `CPUSLEEP` (`$FD91`). Real hardware steals cycles dynamically from the
  65SC02 bus while painting, and `SPRSYS` (`$FC92`) bit 0 (`SPRITEWORKING`) / bit 7 (`MATHWORKING`)
  always read `0` once the write completes.
- **Suzy `ALGO3` and runaway SCB scaling:** Exact hardware stop behavior for extreme or cyclic
  `SCBNEXT` chains and `ALGO3` (`SPRCTL1` bit 4) edge cases have not been measured on real silicon.
- **Mikey LCD exact horizontal timing:** Mikey latches `DISPADR` (`$FD94–$FD95`) at vertical start
  and scans an entire 160-pixel line instantaneously on each Timer 0 underflow during active lines
  (`Timer 2` count `101` down to `0`), rather than dot-by-dot mid-scanline DMA.
- **Audio downsampling & DC filter:** Lynx II stereo output is box-filtered over each 48 kHz sample
  window and passed through a first-order integer DC-blocking high-pass filter (~15 Hz cutoff)
  rather than an analog model of the Lynx II speaker/headphone circuit.
- **Power-on RAM and boot state:** RAM is zero-initialized at reset before HLE decryption, and
  post-boot Mikey/Suzy register defaults reflect public documentation (`cc65` / Epyx docs) rather
  than a real hardware power-on trace.
- **ComLynx:** Single-wire echo and `TXBRK`/`RXBRK` loopback are emulated; no external peer or
  cable framing delay beyond `88` Timer 4 ticks per transmitted byte (`11` bits × `8` clocks) is
  modeled.
