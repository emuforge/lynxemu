# Cartridges and EEPROM

Atari Lynx cartridges are addressed serially through a shift register and intra-block ripple
counter rather than mapped directly into the 65SC02 address space.

## Supported file formats

### `.lnx` (64-byte Handy header)

| Offset | Size | Field |
|---|---:|---|
| `$00–$03` | 4 | Magic `"LYNX"` |
| `$04–$05` | 2 | `BANK0` page size in bytes (little-endian; inferred from payload size if `0`) |
| `$06–$07` | 2 | `BANK1` page size in bytes (little-endian; `0` if unused) |
| `$08–$09` | 2 | Header version |
| `$0A–$29` | 32 | Cartridge title (ASCII, NUL-padded) |
| `$2A–$39` | 16 | Manufacturer (ASCII, NUL-padded) |
| `$3A` | 1 | Rotation (`0` = landscape, `1` = 90° CCW / Left, `2` = 90° CW / Right) |
| `$3B` | 1 | `AUDIN` banking flag (nonzero enables 512-block `BANK0` via `IODAT` bit 4) |
| `$3C` | 1 | EEPROM type (`bits 2..0`: `1..5` = `93C46..93C86`; `bit 6`: 8-bit mode) |
| `$3D–$3F` | 3 | Reserved |
| `$40+` | Rest | Raw cartridge ROM payload (`BANK0`, followed by `BANK1` if present) |

### `.lyx` (raw headerless dump)

Headerless dumps infer `BANK0` page size from file length (`≤ 128 KiB` → 512 B/block, `≤ 256 KiB`
→ 1024 B/block, `> 256 KiB` → 2048 B/block) and enable `AUDIN` banking if the payload exceeds
`page_size0 × 256` bytes.

### `.o` (BLL homebrew executable)

10-byte header (`$80 $08`, 16-bit big-endian `load_addr`, 16-bit big-endian length, ASCII `"BS93"`)
followed by raw 65SC02 code loaded directly into RAM at `load_addr`, bypassing stage-0 decryption.

## Shift-register block addressing

Cartridges contain 256 blocks per bank (or 512 blocks when `AUDIN` selects an upper half), each
`page_size0` bytes long (`512`, `1024`, or `2048` bytes).

### Example: reading a block from `BANK0`

1. The 65SC02 shifts 8 block-number bits (MSB first) into the cartridge's 8-bit shift register:
   for each bit, it writes the bit to Mikey **`IODAT` (`$FD8B`) bit 1 (`CART_ADDR_DATA`)**, then
   pulses **`SYSCTL1` (`$FD87`) bit 0 (`CART_ADDR_STROBE`)** high and low.
2. Each rising edge on `CART_ADDR_STROBE` shifts `CART_ADDR_DATA` into `shift_reg` and resets the
   intra-block byte counter (`counter`) to `0`.
3. For 512-block cartridges (`use_audin`), the game drives **`IODAT` bit 4 (`AUDIN`)** (with
   `IODIR` bit 4 set to output) to select the lower (`0`) or upper (`1`) 256 blocks.
4. Each read from Suzy **`RCART0` (`$FCB2`)** returns `bank0[block * page_size0 + counter]` and
   increments `counter` modulo `page_size0` (`RCART1` `$FCB3` reads `BANK1`).

## Microwire serial EEPROM (`93C46`–`93C86`)

| Variant | Header code | Capacity | 16-bit address bits |
|---|---:|---:|---:|
| `93C46` | 1 | 128 B | 6 |
| `93C56` | 2 | 256 B | 8 |
| `93C66` | 3 | 512 B | 8 |
| `93C76` | 4 | 1024 B | 10 |
| `93C86` | 5 | 2048 B | 10 |

Cartridges wire `SYSCTL1` bit 0 to chip select (`CS`), `RCART0` accesses to clock (`CLK`), and
Mikey `IODAT` bit 4 (`AUDIN`) to `DI`/`DO` (read back via `$FD86` bit 7 or `$FD8B` bit 4).
`lynxemu` implements the full Microchip Microwire command set (`READ`, `WRITE`, `EWEN`, `EWDS`,
`ERASE`, `ERAL`, `WRAL`) in both 16-bit and 8-bit modes and persists EEPROM bytes through
`forge-app`'s battery save interface.

## Screen orientation and title identification

- **Title ID (`lynxemu_core::lab::identify`):** lowercase SHA-1 digest of the ROM payload with any
  64-byte `.lnx` header stripped, so `.lnx` and `.lyx` dumps of the same cartridge share one ID.
- **Automatic portrait rotation (`preferred_rotation`):** uses the `.lnx` header rotation byte when
  nonzero. For headerless `.lyx` dumps (or `.lnx` dumps with a zero rotation byte), front ends and
  the lab consult a small metadata lookup in `lab.rs` for known vertical cartridges when the user's
  **Screen Rotation** setting is `Auto`. Hardware emulation in `Lynx` never inspects this table;
  it rotates only the presented RGBA output and front-end D-pad mapping.

## Sources and guesses

- **Sources:** Handy `.lnx` header specification, Bastian Schick's BLL `.o` docs, `cc65`
  `bootldr.s` / `seclynxblock` shift-register docs, and Microchip 93C46–93C86 data sheets.
- **Guesses / simplifications:** EEPROM writes complete immediately without modeling millisecond
  programming busy delays (`DO` returns ready immediately after the final data bit).
