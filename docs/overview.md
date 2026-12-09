# Atari Lynx games

lynxemu runs Atari Lynx cartridges and homebrew straight from `.lnx`, `.lyx`, `.o`, or `.zip` files
with no external boot ROM required. [Status](status.md) says what works today.

## Where it comes from

lynxemu is our own implementation in Rust under MPL-2.0, written from public Atari Lynx hardware
documentation and tests (not a port of another emulator). [How it was made](how-it-was-made.md) and
[the credits](../ATTRIBUTION.md) describe every source used.

## What we added

- **Built-in HLE boot loader:** commercial cartridges decrypt and start with no external
  `lynxboot.img` file ([Built-in HLE boot loader](hw/boot.md)).
- **Shared CMOS 65SC02 core:** `Variant::Cmos65sc02` in `forge-6502`, shared with other emuforge
  cores ([CPU and memory map](hw/cpu-and-memory.md)).
- **Automatic handheld orientation:** portrait and landscape screen and D-pad rotation from
  cartridge metadata, with live manual override in the menu ([Cartridges and EEPROM](hw/cartridges.md#screen-orientation-and-title-identification)).
- **Event-driven speed with bit-exact output:** lazy Mikey catch-up, wait-loop skipping, and
  specialized Suzy sprite loops cut headless frame time by 2.6×–4.5× with identical RAM, video,
  and audio ([Performance](performance.md)).
- **Standard emuforge modes:** standalone app, libretro core, WebAssembly core, compatibility lab,
  and headless developer CLI.
