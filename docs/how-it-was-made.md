# How it was made

AI agents wrote `lynxemu` together with an owner of emuforge, from scratch under MPL-2.0, using
public Atari Lynx hardware documentation and tests rather than porting another emulator.

## Owner decisions

- **From scratch under MPL-2.0:** Reusing and extending `forge-6502` with `Variant::Cmos65sc02`,
  rather than porting an existing C++ or GPL emulator.
- **Built-in HLE stage-0 cartridge boot:** Commercial Atari Lynx cartridges begin with a small
  encrypted stage-0 loader block (51-byte blocks decrypted with `c^3 mod N` where `e = 3`). The
  owner approved implementing the publicly documented decryption routine and 51-byte public
  verification modulus (`42Bastian/new_bll` `lynxenc`, Zlib) inside our own Rust HLE boot loader
  so commercial `.lnx`/`.lyx` games run without any external `lynxboot.img` file (Commandment 3).
- **No real-hardware debug interface:** `lynxemu` was developed and verified from public hardware
  specifications, unit tests (including `cc65`'s public bootloader vector), and the owner's own
  game dumps; hardware-specific timing assumptions are documented as guesses until measured on
  real silicon.

## Sources used and not used

- **Used:** Epyx / Atari Lynx public hardware documentation, Bastian Schick (`42Bastian`) public
  docs and `new_bll`/`lynxenc` cartridge framing docs, `cc65` (`lynx.inc`, `bootldr.s`,
  `sp65/lynxsprite.c`, Zlib), GTE/WDC G65SC02 public data sheets, Bruce Clark's *Decimal Mode*,
  and Microchip 93Cxx Microwire EEPROM data sheets.
- **Not used:** Source code of any other Atari Lynx emulator (Handy, Mednafen, Felix, Gearlynx,
  Holani), Atari's 512-byte boot ROM binary or disassemblies of it, or leaked SDK documents.
- **What cannot be ruled out:** Because AI agents participated, `lynxemu` is called "our own
  implementation, written from public documentation and tests", not a clean room.
