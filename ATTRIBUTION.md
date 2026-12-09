# Attribution

**lynxemu is our own implementation, written from public documentation and tests,** and not a port
of an emulator. Our code is MPL-2.0 (`COPYING`). It is not called a clean room: AI agents write it
with a person, and what they learned in their training cannot be ruled out.
[How it was made](docs/how-it-was-made.md) says how, and
[the harness](https://github.com/emuforge/harness/blob/main/guides/from-scratch.md) has the general
rules.

It rests on the research of many people. They have no part in lynxemu: please report its problems
here, and not to them. If somebody is missing or something is wrong, please say so: that comes
first.

## The people whose research it rests on

- **Epyx / Atari Lynx Hardware Documentation** and **Bastian Schick (`42Bastian`)**, for public
  hardware register specifications of Mikey, Suzy, the 65SC02 memory map, timers, audio, sprite
  engine, and the BLL `.o` executable format.
- **Shawn Jefferson, Karri Kaksonen, and Ullrich von Bassewitz (`cc65`, Zlib)**, for `asminc/lynx.inc`,
  `libsrc/lynx/bootldr.s`, and `src/sp65/lynxsprite.c`, used for hardware register facts, the
  cartridge shift-register clocking sequence, sprite quadrant/packet encoding facts, and the
  public bootloader decryption test vector.
- **David Huseby (`42Bastian/new_bll` `lynxenc`, Zlib)**, for documenting the Atari Lynx stage-0
  cartridge framing (`256 - blocks`, `0x15` magic byte, cumulative delta encoding) and the public
  51-byte verification modulus used by our built-in HLE boot loader.
- **Bruce Clark** (*Decimal Mode*, 6502.org tutorials, Appendix A) and the **GTE/WDC G65SC02**
  public data sheets, for the CMOS 65SC02 instruction set in `forge-6502`.
- **Microchip Technology**, for the public 93C46/93C56/93C66/93C76/93C86 Microwire serial EEPROM
  data sheets.

## Not used

- The source code of any Atari Lynx emulator (including Handy, Mednafen, Felix, Gearlynx, and
  Holani), in any language or form.
- Atari's 512-byte hardware boot ROM (`lynxboot.img`) or any disassembly of it. (The 51-byte
  public modulus used to decrypt commercial stage-0 cartridge headers is taken from public
  community documentation as an explicit owner decision; see [How it was made](docs/how-it-was-made.md).)
- Leaked or confidential documents.

## Crates that it is built with

`cargo deny check` checks that the license of each dependency is allowed (`deny.toml`).

| Crate | By | License | Used for |
|---|---|---|---|
| [forge](https://github.com/emuforge/forge) (`forge-6502`, `forge-state`, `forge-app`, `forge-libretro`, `forge-wasm`, `forge-sweep`) | emuforge | MPL-2.0 (`forge-libretro` includes libretro types from `libretro.h`, MIT) | the 65SC02 CPU, savestates, standalone app, libretro core, WebAssembly core, and compatibility lab |
