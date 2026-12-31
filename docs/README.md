# lynxemu

lynxemu is an Atari Lynx emulator core written from public hardware documentation and tests in pure
Rust. It includes its own built-in HLE stage-0 cartridge boot loader, so no external `lynxboot.img`
boot ROM is required: your own game file is the only file needed.

These pages are built from the `docs/` folder of [the repository](https://github.com/emuforge/lynxemu)
at `main`. Per-game test results live in the
[compatibility database](https://emuforge.org/emulators/lynxemu/compatibility/), never in these pages.

## Ecosystem

lynxemu runs standalone and across the broader [emuforge](https://emuforge.org) ecosystem:

- **[emuforge frontend](https://emuforge.org/frontend/):** one multi-system app for Linux, macOS,
  Windows, Android, and iOS that downloads SHA-256-verified `forge-c` cores on demand and shares
  EEPROM saves and savestates with standalone builds.
- **[emuserver](https://emuforge.org/server/):** self-hosted server for your own game library with
  in-browser play, server streaming, cross-device save sync, and pairing with the emuforge app.
- **[wasmemu](https://emuforge.org/web/):** embeddable WebAssembly player (`<emuforge-player>`,
  `wasmemu-pack`) serving lynxemu's `stable` and `nightly` browser cores at `wasmemu.emuforge.org`.

## Using and building

- **[Using lynxemu](using.md)**: running cartridges and BLL homebrew, controls, rotation and LCD
  settings, EEPROM saves, and platform notes.
- **[Status](status.md)**: implemented hardware subsystems and apps, commandments status, and known
  gaps.
- **[Features](features.md)**: emuforge base features, Atari Lynx hardware coverage, and
  default-built extras.
- **[Development](development.md)**: building, `tools/check.sh`, `lynxemu-dev`, `lynxemu-lab`, and
  unit/invariant tests.
- **[Releasing](releasing.md)**: CI workflows, published artifacts per platform, provenance
  attestations, and local release builds.
- **[Releases](releases.md)**: versioned release notes for stable tags.

## Design

- **[Architecture](architecture.md)**: crates, 16 MHz clocking, frame stepping, Mikey/Suzy
  interactions, and lazy catch-up.
- **[Performance](performance.md)**: core benchmarks, profiling, and bit-for-bit verified
  optimizations.
- **[Savestates](savestates.md)**: `forge-state` container format, versioned section table, and
  atomic validation rules.
- **[How it was made](how-it-was-made.md)**: owner decisions, agent work, public sources, and
  verification caveats.

## Hardware and formats

- **[The hardware](hw/README.md)**: system block diagram linking the 65SC02 CPU and `MAPCTL`,
  Mikey (timers, audio, LCD, UART), Suzy (math, sprites, inputs), cartridges and Microwire EEPROM,
  and the built-in HLE boot loader.

lynxemu is licensed under the Mozilla Public License 2.0 (`COPYING`). Full credits and sources are
in [Attribution](../ATTRIBUTION.md). No game, boot ROM, or other console data is included.
