# Using lynxemu

How to run Atari Lynx cartridges and BLL homebrew, configure controls, rotation, and LCD settings,
manage EEPROM saves and savestates, and use lynxemu across supported platforms.

## Starting a game

lynxemu opens Atari Lynx files in `.lnx` (64-byte Handy header), `.lyx` (raw headerless dump),
`.o` (BLL homebrew executable), or `.zip` format. Your game file is the only file required:
lynxemu includes its own built-in HLE stage-0 cartridge boot loader instead of requiring
`lynxboot.img`.

- **Graphical picker:** start `lynxemu` with no arguments (from your desktop menu, Finder/Dock on
  macOS, or the app icon on Android/iOS) to open a native file picker.
- **Command line:**

```sh
lynxemu path/to/game.lnx [options]
lynxemu path/to/homebrew.o [options]
```

Common command-line options (shared across `forge-app` emulators):

| Option | Effect |
|---|---|
| `--data-dir DIR` | Override the data folder (EEPROM saves, states, screenshots, settings) |
| `--fullscreen` | Start in fullscreen and save the setting |
| `--volume N` | Set output volume (`0` to `100`) for this run |
| `--state N\|FILE` | Start directly from savestate slot `0`..`9` or a `.state` file |
| `--log LEVEL` | Log verbosity: `off`, `error`, `warn`, `info` (default), `debug`, `trace` |
| `--frames N` | Exit after `N` frames (for automated runs) |
| `--screenshot-at N` | Save a screenshot at frame `N` |
| `--screenshot-dir DIR` | Directory for screenshots (default: `screenshots/` in the data folder) |
| `--control[=PATH]` | Open a local Unix control socket alongside the window |
| `--core` | Run headless-menu mode driven by JSON over stdin/stdout for a front end |
| `--install-desktop` | Install the Linux desktop entry and icon in `~/.local/share` |
| `--install-libretro [DIR]` | Install the bundled libretro core and `.info` file |
| `--version`, `--help` | Print build version/commit or command-line help |

## Controls

All nine Atari Lynx controls are mapped onto emuforge's standard gamepad and keyboard layout.
Every binding can be customized from the menu's **Controls** page and is saved to `controls.txt`.

### Emulator hotkeys

| Key / Input | Action |
|---|---|
| `F1`, `Escape`, or gamepad Guide button | Open or close the menu (pauses the game) |
| `F2` / `F4` | Save / load state in the current slot |
| `F6` / `F7` | Previous / next savestate slot (`0` to `9`) |
| `F11`, `Alt+Enter`, or double-click | Toggle fullscreen |
| `F12` | Save a JPEG screenshot |
| Fast forward / Rewind | Shared `forge-app` controls configurable in the menu |

### Default Atari Lynx controller mapping

| Gamepad (by position) | Atari Lynx control |
|---|---|
| D-pad or left stick | Directions (`up`, `down`, `left`, `right`; automatically rotated when **Auto-Rotate D-Pad** is enabled) |
| East / South | `A` (outer button) / `B` (inner button) |
| `L1` / `R1` | `Option 1` / `Option 2` |
| Start | `Pause` |

## Settings

Press `F1`, `Escape`, or the gamepad Guide button in standalone mode to open the shared
`forge-app` mini-frontend pause menu. It supports gamepad, keyboard, mouse, and touch navigation
across 16 languages (matching the OS locale automatically), with DPI-aware landscape and portrait
layouts, ten savestate slot cards with thumbnails, and categorized display, audio, core, controls,
and touch settings.

The menu contains shared `forge-app` settings (Fullscreen, Aspect, Integer scaling, VSync, Show
FPS, Volume, Rewind) plus the Atari Lynx settings below (defined in `apps/lynxemu/src/lib.rs`).
Every Atari Lynx setting applies live without resetting the game.

| Setting | Key | Values (default first unless noted) | Applies |
|---|---|---|---|
| Screen Rotation | `rotation` | `Auto`, `Landscape`, `Left (90° CCW)`, `Right (90° CW)`, `180° (Flipped)` | Immediately |
| Auto-Rotate D-Pad | `rotate_input` | On (default) / Off | Immediately |
| LCD Color Correction *(extra)* | `color_correction` | `Off`, `Atari Lynx` | Immediately |
| LCD Ghosting *(extra)* | `lcd_ghosting` | `Off`, `2 Frames`, `3 Frames`, `4 Frames` | Immediately |
| Audio Output | `audio_mode` | `Stereo (Lynx II)`, `Mono (Lynx I)` | Immediately |
| Audio Low-Pass Filter | `audio_lowpass` | Off (default) / On | Immediately |
| Refresh Rate Override *(extra)* | `force_60hz` | `Native`, `60 Hz`, `75 Hz` | Immediately |

Notes on settings:

- **Screen Rotation `Auto`:** Uses the `.lnx` header's rotation byte when present, or falls back to
  a front-end orientation lookup for known vertical cartridges. Aspect ratio automatically adjusts
  between `160:102` (landscape / 180-degree) and `102:160` (portrait).
- **LCD extras (`lcd` feature):** Powered by `forge-extra-lcd`; when set to `Off`, no LUT or frame
  history buffer is allocated and pixels pass through unmodified.
- **Refresh Rate Override (`refresh` feature):** Defaults to `Native` (the Lynx's hardware Timer 0
  / Timer 2 refresh rate, typically `~59.90 Hz` or `75 Hz` depending on the game); `60 Hz` and
  `75 Hz` override presentation pacing without altering core simulation timing.

## Data directory, EEPROM saves, and savestates

Default location: `$XDG_DATA_HOME/lynxemu` (or `~/.local/share/lynxemu`) on Linux, standard app
data paths on macOS/Windows, and app-private storage on Android/iOS.

- **Microwire EEPROM saves:** Cartridges declaring a `93C46`, `93C56`, `93C66`, `93C76`, or
  `93C86` serial EEPROM persist their 128 B to 2 KiB EEPROM contents automatically per game.
- **Savestates:** Ten slots per game (`slot0` to `slot9`) with thumbnails, stored under
  `states/<game id>/`. See [Savestates](savestates.md) for format details.

## Platform notes and the emuforge ecosystem

- **Linux (x86-64 and arm64, glibc and musl):** AppImage and `.tar.gz` bundles, plus standalone
  `lynxemu-lab` and libretro/core archives.
- **macOS (universal: Apple silicon and Intel):** Unpack `lynxemu.app` from the `.zip`. Pre-releases
  are ad-hoc signed; allow the app once in Privacy & Security or remove `com.apple.quarantine`.
  `lynxemu.app` also bundles `liblynxemu_libretro.dylib` for `--install-libretro`.
- **iOS (arm64):** Unsigned/ad-hoc `.ipa` for sideloading and `lynxemu_core.framework` (`forge-c`
  core) in `*-arm64-ios-core.zip`.
- **Windows (x86-64):** Portable `.zip` with static MSVC CRT (`lynxemu.exe` and
  `lynxemu_libretro.dll`) plus a standalone libretro archive.
- **Android (arm64):** Install the signed `.apk`, or load `lynxemu_libretro_android.so` from the
  Android libretro zip.
- **WebAssembly (`wasm32`) and [wasmemu](https://emuforge.org/web/):** Zero-import `lynxemu.wasm`
  module paired with `forge`'s shared `emuforge-worker.mjs` runtime and `wasmemu-ui.wasm`
  in-game overlay. Published automatically to the `stable` and `nightly` channels at
  `wasmemu.emuforge.org` for embedding with `<emuforge-player>` or bundling with `wasmemu-pack`.
- **[emuforge frontend](https://emuforge.org/frontend/):** Multi-system desktop and mobile app
  that downloads lynxemu's SHA-256-verified `forge-c` core on demand and shares EEPROM saves and
  savestates with standalone builds.
- **[emuserver](https://emuforge.org/server/):** Self-hosted library server that plays your games
  in any browser via WebAssembly or streams them from the server, pairs with the emuforge app for
  native playback, and syncs saves and savestates across devices.
- **Libretro and `forge-c` (`apps/lynxemu-libretro`):** Dual-exports both standard libretro
  (`retro_*`) and `forge-c` (`emuforge_*`) symbols, with embedded Atari Lynx controller
  SVG/layout, icon, and header-stripped payload SHA-1 identification.
