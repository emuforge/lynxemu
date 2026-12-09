# Cartridges, EEPROM and HLE Boot

## File Formats

- **`.lnx`:** 64-byte Handy header (`"LYNX"` magic, `BANK0`/`BANK1` page sizes, title,
  manufacturer, screen rotation, `AUDIN` banking flag, and EEPROM type) followed by ROM payload.
- **`.lyx`:** Headerless raw cartridge image; page size is inferred from file length (`512`,
  `1024`, or `2048` bytes per block).
- **`.o` (BLL):** Homebrew RAM executable (`$80 $08` + big-endian load address & length + `"BS93"`).

## Shift-Register Addressing & EEPROM

Cartridge blocks are selected by clocking 8 bits into a shift register: rising edges on `SYSCTL1`
bit 0 (`CART_ADDR_STROBE`) shift `IODAT` bit 1 (`CART_ADDR_DATA`) in and reset the intra-block
byte counter to 0. Each read of `RCART0`/`RCART1` (`$FCB2`/`$FCB3`) advances the counter. Carts
using `AUDIN` (`IODAT` bit 4) select a second 256-block half of `BANK0`. Optional Microwire serial
EEPROMs (`93C46`–`93C86`) store persistent saves.

## HLE Stage-0 Boot Loader

At reset, `lynxemu` initializes Mikey and Suzy registers to post-boot defaults and decrypts the
first stage-0 cartridge frame from `BANK0` (count byte `256 - blocks` followed by `blocks` 51-byte
ciphertext chunks decrypted via `c^3 mod N`, verified against magic `$15`, and delta-decoded into
RAM at `$0200`), then begins execution at `$0200` with the cartridge counter positioned directly
after the frame.
