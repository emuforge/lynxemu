# Releases

Versioned release notes for lynxemu. Per-game test results live in the
[compatibility database](https://emuforge.org/emulators/lynxemu/compatibility/), never in release
notes.

## 0.1.2

Shared `forge` runtime upgrade bringing the standalone mini-frontend pause menu, cross-platform
savestate handling, Android performance hints, and `wasmemu` WebAssembly runtime integration.

- **Shared mini-frontend pause menu:** standalone builds on desktop and mobile now use `forge-app`'s
  in-game pause overlay with 16-language localization (matching OS locale automatically), DPI-aware
  landscape and portrait layouts, savestate slot cards with thumbnails, and mouse, keyboard,
  gamepad, and touch navigation.
- **Cross-platform savestates:** `forge-state` and `forge-app` now support section peek/skip and
  `EMUFORG` auto-unpack for seamless savestate sharing across standalone, `emuforge` frontend,
  `emuserver`, and `wasmemu`.
- **Android performance hints:** enables `forge-app`'s Android ADPF `APerformanceHint` frame-pacing
  hints.
- **WebAssembly and `wasmemu`:** integrates `forge`'s shared `emuforge-worker.mjs` runtime, 180 ms
  audio ring-buffer latency cap, `soundRate` reporting on every audio packet, `wasmemu-ui.wasm`
  overlay support, and automatic publishing to `wasmemu.emuforge.org`'s `stable` channel.
- **Developer CLI and docs:** `lynxemu-dev --help` now exits cleanly with status 0, `tools/check.sh`
  runs the `bins` verification step, and documentation covers the full emuforge ecosystem
  (`emuforge` frontend, `emuserver`, and `wasmemu`).

## 0.1.1

The same emulation as 0.1.0, with the newer shared app and core interface from `forge`.

- **Smaller downloads:** the Linux programs, libraries and AppImages have no debug information. CI keeps
  it apart, for reading crash reports.
- **Every button has a default key,** also one that a gamepad does not have.
- **For front ends:** core interface 0.3. A page is told the exact shape of the picture, so a game in a
  browser looks as it does in the app.
- **The app** looks at gamepads less often while there is none, which uses less of the processor.

## 0.1.0 - Alpha baseline

First alpha baseline release of lynxemu, an Atari Lynx emulator core written from public hardware
documentation and tests in pure Rust under MPL-2.0.

### Supported console and formats

- **Atari Lynx (Lynx I and Lynx II stereo):** `.lnx` (64-byte Handy header), `.lyx` (raw headerless
  dumps), `.o` (BLL homebrew executables), and `.zip` archives, with `BANK0`/`BANK1`/`AUDIN`
  shift-register block addressing and Microwire serial EEPROM saves (`93C46` through `93C86`,
  8-bit and 16-bit modes).
- **Built-in HLE stage-0 boot loader:** No external `lynxboot.img` file is needed; commercial
  cartridges decrypt (`c^3 mod N`) into `$0200` and execute `$FE00`/`$FE4A` boot traps directly.

### Published platforms and packaging

- **Linux:** x86-64 and arm64, both glibc 2.28+ and Alpine/musl (`AppImage`, `.tar.gz`,
  `lynxemu-lab`, and dual-export libretro / `forge-c` archives).
- **macOS:** universal (`arm64` + `x86_64`) `.app` bundle and universal libretro / `forge-c` core.
- **iOS:** arm64 `.ipa` for sideloading and `lynxemu_core.framework` (`forge-c`).
- **Windows:** portable x86-64 `.zip` (static MSVC CRT) and standalone libretro / `forge-c` core.
- **Android:** signed arm64 `.apk` and libretro / `forge-c` core.
- **WebAssembly:** zero-import `wasm32` bundle (`lynxemu.wasm`, `lynxemu.json`, `emuforge-wasm.mjs`,
  `emuforge-wasm.d.ts`).

### Hardware and core highlights

- 4 MHz CMOS G65SC02 CPU (`forge-6502` `Variant::Cmos65sc02`) with full 64 KiB RAM and dynamic
  `MAPCTL` (`$FFF9`) overlays.
- Mikey (`$FD00..$FDFF`): all 8 chainable down-counting timers, `INTRST`/`INTSET` IRQ controller,
  `160x102` 4bpp 4,096-color scanline LCD with per-line palette and 180-degree `DISPCTL` flip,
  4 polynomial LFSR audio channels with Lynx II stereo panning/attenuation and 48 kHz downsampling,
  GPIO, and ComLynx UART single-wire TX/RX echo.
- Suzy (`$FC00..$FCFF`): hardware 16x16 multiply (signed/unsigned + accumulate) and 32/16 unsigned
  divide, full SCB sprite blitter (literal and packed/RLE, 1 to 4 bpp, scaling, stretch, tilt,
  4 quadrants, all 8 sprite types, collision depository, `EVER_ON`), joypad, Pause, and
  `SPRSYS.LEFTHAND` D-pad swapping.
- Versioned `forge-state` savestates (`LYNX`, `6502`, `MIKY`, `SUZY`, `CART`, `EEPR`), atomic
  clone-and-swap loading, ten savestate slots with thumbnails, and lazy Mikey / specialized Suzy
  sprite optimizations.
- Core settings (`Screen Rotation` with `Auto`/`Landscape`/`90° CCW`/`90° CW`/`180°`,
  `Auto-Rotate D-Pad`, `Audio Output` Stereo/Mono, `Audio Low-Pass Filter`) plus default-built
  extras (`LCD Color Correction`, 2/3/4-frame `LCD Ghosting` via `forge-extra-lcd`, and
  `Refresh Rate Override` Native/60 Hz/75 Hz).

### Known limitations

- Multi-console ComLynx serial linking is not yet implemented (single-wire local echo and break
  loopback are supported).
- Suzy paints SCB chains synchronously on `SPRGO` with an approximate `pending_ticks` cycle hold
  rather than cycle-interleaved bus stealing; `ALGO3` and runaway cyclic SCB edge cases have not
  been measured on physical silicon.
- Mikey LCD scans lines atomically on `Timer 0` borrow-out rather than dot-by-dot mid-scanline DMA.
- Commercial boot splash / "INSERT GAME" animation is bypassed in favor of direct `$0200` entry.

### Links

- [Using lynxemu](using.md) | [Status](status.md) | [Features](features.md) |
  [Architecture](architecture.md) | [Savestates](savestates.md) | [Releasing](releasing.md) |
  [Attribution](../ATTRIBUTION.md)
- [Compatibility database](https://emuforge.org/emulators/lynxemu/compatibility/)

## 0.0.1

Early development tag (`79a6290`) introducing dual-exported `forge-c` v0.2 (`emuforge_*`) alongside
`retro_*` in `lynxemu-libretro`, embedded Atari Lynx controller SVG/layout assets, and
header-stripped payload SHA-1 identification.
