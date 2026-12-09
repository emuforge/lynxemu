# Built-in HLE boot loader

Commercial Atari Lynx consoles contain a 512-byte hardware boot ROM (`$FE00–$FFFF`) that
initializes Mikey and Suzy, decrypts the cartridge's stage-0 loader from `BANK0` into RAM at
`$0200`, and jumps to `$0200`. Following emuforge's
[Commandment 3](https://github.com/emuforge/harness/blob/main/guides/commandments.md), `lynxemu`
replaces this boot sequence with its own Rust HLE loader (`crates/lynxemu-core/src/boot.rs`) so
**no external `lynxboot.img` file is ever required**.

No bytes or disassembled code from Atari's boot ROM are included. The decryption framing and
51-byte public verification modulus come from public Atari Lynx cartridge documentation (`cc65`
`libsrc/lynx/bootldr.s` and `42Bastian/new_bll` `lynxenc`, both Zlib-licensed), approved as an
explicit owner decision ([How it was made](../how-it-was-made.md)).

## Step-by-step stage-0 cartridge boot

At reset (`Lynx::reset`):

1. **Hardware defaults:** RAM (`$0000–$FFFF`) is cleared to `0`, Mikey is initialized to post-boot
   defaults (`MAPCTL = $00`, standard ~60 Hz `Timer 0`/`Timer 2` configuration, LCD enabled), Suzy
   resets with `SUZYBUSEN = $01` and `HSIZOFF = VSIZOFF = $007F`, and the cartridge resets to
   `BANK0` block 0, byte 0.
2. **Homebrew bypass:** If the loaded image is a BLL `.o` executable, its payload is copied
   directly to `load_addr` and the CPU starts at `load_addr`.
3. **Zero-page pointer:** For `.lnx`/`.lyx` cartridges, the HLE loader sets zero-page destination
   pointer `($05:$06) = $0200`.
4. **Frame decryption (`boot::decrypt_frame`):**
   - Reads the leading `count_byte` from `BANK0`; the number of 51-byte blocks is
     `blocks = (0u8.wrapping_sub(count_byte))` (valid range `1..=5`).
   - For each block, reads 51 ciphertext bytes from `BANK0` in reverse order into a 408-bit
     big-endian integer `c` and computes `m = c^3 mod N` using the publicly documented 51-byte
     modulus `N`.
   - Checks that `m[0] == $15` (framing magic byte, recorded in `BootResult::verified`).
   - Delta-decodes the remaining 50 bytes in reverse order (`acc = acc.wrapping_add(delta)`) into
     RAM starting at `$0200`.
5. **CPU handoff:** The 65SC02 starts at `PC = $0200` with `S = $FF` and the cartridge counter
   positioned immediately after the encrypted frame, ready for the game's stage-0 loader to read
   its secondary loader from `RCART0` (`$FCB2`).

## HLE boot ROM traps (`$FE00` and `$FE4A`)

While `MAPCTL` bit 2 is `0` (boot ROM mapped at `$FE00–$FFF7`), commercial stage-0 loaders rely on
two entry points before mapping `$FE00–$FFFF` to RAM:

| Entry PC | Purpose | What `lynxemu` does |
|---|---|---|
| `$FE00` | `SET_CART_BLOCK(A)` | Selects cartridge block `A` and resets the intra-block counter to `0` (`cart.select_block(cpu.a)`), then lets the 65SC02 execute the `$60` (`RTS`) stub byte at `$FE00` so stack and cycle timing stay exact. |
| `$FE4A` | Decrypt next encrypted frame | Reads destination address `dest` from ZP `($05:$06)` (commercial loaders typically update `$05:$06` to `$0300`), runs `boot::decrypt_frame(cart, ram, dest)`, and jumps back to `$0200` where the stage-0 loader dispatches into the newly decrypted frame. |

Any other read from `$FE00–$FFF7` while boot ROM is mapped returns `$60` (`RTS`) and increments
`Lynx::rom_access_count` (visible in `lynxemu-dev run` and `lynxemu-lab` notes).

## Verification

`crates/lynxemu-core/src/boot.rs` includes a unit test (`decrypts_cc65_bootloader_vector_exactly`)
that runs `boot_cartridge` against the 52-byte encrypted bootloader vector published in `cc65`'s
`libsrc/lynx/bootldr.s` and asserts exact byte-for-byte match against all 50 expected plaintext
bytes at `$0200–$0231` plus exact post-frame cartridge counter alignment.

## Differences from the hardware boot ROM

- No Atari boot splash screen or "INSERT GAME" animation is drawn; execution enters `$0200`
  directly at reset.
- Unverified frames (where `m[0] != $15`) set `BootResult::verified = false` rather than locking
  up the console, allowing homebrew and test ROMs with custom loaders to be diagnosed cleanly.
- If a cartridge ever reads undocumented internal code bytes inside `$FE00–$FFF7` as data while
  `MAPCTL` bit 2 is `0`, it sees `$60` rather than hardware ROM bytes (`rom_access_count` flags
  this).
