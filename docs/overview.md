# Atari Lynx games

lynxemu runs Atari Lynx cartridges and homebrew straight from `.lnx`, `.lyx`, `.o`, or `.zip` files
with no external boot ROM required. [Status](status.md) says what works today.

## Where it comes from

lynxemu is our own implementation in Rust under MPL-2.0, written from public Atari Lynx hardware
documentation and tests (not a port of another emulator). [How it was made](how-it-was-made.md) and
[the credits](../ATTRIBUTION.md) describe every source used.

## What we added

- CMOS `Variant::Cmos65sc02` in `forge-6502` (shared with other emuforge cores).
- Built-in HLE stage-0 cartridge boot loader so commercial cartridges run with no external BIOS file.
- Automatic portrait/landscape screen and D-pad rotation from cartridge headers, with manual override.
- Standalone app, libretro core, WebAssembly core, compatibility lab, and headless developer CLI.
