# How it was made

AI agents wrote `lynxemu` together with an owner of emuforge. It is **not** a port of another
emulator: it is our own implementation in Rust under MPL-2.0, written from public Atari Lynx
hardware documentation, chip data sheets, and tests. This page records what the owner decided, what
sources were used, how the core was built and checked, and what it can and cannot prove.

The general rules are in
[the harness](https://github.com/emuforge/harness/blob/main/guides/from-scratch.md).
[The credits](../ATTRIBUTION.md) name the researchers whose public work this rests on.

## What the person decided, and what agents did

| The person (an owner of emuforge) | Agents |
|---|---|
| Write `lynxemu` **from scratch under MPL-2.0**, extending shared `forge-6502` with `Variant::Cmos65sc02` rather than porting an existing C++ emulator | Surveyed public Atari Lynx documentation, chip data sheets, cartridge/homebrew formats, and existing emulators' licenses before writing code |
| **Built-in HLE stage-0 cartridge boot** using the publicly documented `c^3 mod N` framing and 51-byte verification modulus (`42Bastian/new_bll` `lynxenc`, Zlib) so commercial cartridges run with no external `lynxboot.img` file (Commandment 3) | Implemented `Variant::Cmos65sc02` in `forge-6502`, the Mikey/Suzy/Cartridge/EEPROM/HLE boot crates, front ends, lab, and unit tests |
| Retail licensed Atari Lynx titles only in `lynxemu-lab`'s `games.tsv` | Built `lynxemu-dev` and `lynxemu-lab`, ran headless sweeps, audio audits, and bit-exact optimization rounds |
| Interactive playtesting on the person's own games and verification of controls, audio, rotation, and CPU usage | Investigated bugs found during playtesting and sweeps, wrote fixes with regression tests, and wrote this documentation |
| Chose the logo and approved publishing the initial compatibility batch | Packed and inspected screenshots, validated the compatibility database, and published releases |

The games tested are the owner's own dumps; they remain in place on disk and are only read in
memory. No real Atari Lynx hardware debug interface was available during initial development, so
unmeasured hardware timing details are documented as guesses in [Status](status.md#known-gaps-and-guesses).

## Sources used and not used

| Used | Not used |
|---|---|
| Epyx / Atari Lynx public hardware specifications and Bastian Schick (`42Bastian`) public docs | Source code of any other Atari Lynx emulator (Handy, Mednafen, Felix, Gearlynx, Holani) in any language or form, including HDL/FPGA cores |
| `cc65` (`asminc/lynx.inc`, `libsrc/lynx/bootldr.s`, `src/sp65/lynxsprite.c`, Zlib) for register definitions, shift-register clocking, sprite packet facts, and the public bootloader test vector | Atari's 512-byte boot ROM (`lynxboot.img`) or any disassembly or decompilation of it |
| `42Bastian/new_bll` `lynxenc` (Zlib) for the stage-0 cartridge framing (`256 - blocks`, `$15` magic, delta encoding) and public 51-byte verification modulus | Leaked or confidential SDK documents |
| GTE/WDC G65SC02 public data sheets and Bruce Clark's *Decimal Mode* for `forge-6502` `Variant::Cmos65sc02` | Another emulator's game-specific hacks or ROM database lists |
| Microchip 93C46/93C56/93C66/93C76/93C86 public Microwire EEPROM data sheets | |

- **Not a clean room:** Because AI agents participated, `lynxemu` is described as *"our own
  implementation, written from public documentation and tests"*, never as a clean room, because
  training exposure cannot be ruled out.

## How it was built, in order

### 1. Extending `forge-6502` with `Variant::Cmos65sc02`

Because the Atari Lynx's Mikey ASIC integrates a 4 MHz CMOS 65SC02, CMOS support was added directly
to emuforge's shared `forge-6502` crate (`Variant::Cmos65sc02`) so future 65C02/65SC02 cores share
it: `BRA`, `PHX`/`PLX`/`PHY`/`PLY`, `STZ`, `TRB`/`TSB`, `INC A`/`DEC A`, `(zp)` indirect
addressing, `(abs,X)` indexed `JMP`, `BIT` immediate/indexed, fixed `JMP ($xxFF)` page-crossing,
CMOS BCD flag behavior, and `WAI`/`STP`.

### 2. Core hardware and built-in HLE boot

`crates/lynxemu-core` was written around plain-data modules (`mikey.rs`, `suzy.rs`, `cart.rs`,
`eeprom.rs`, `boot.rs`, `input.rs`, `lab.rs`) with `#![forbid(unsafe_code)]` and `forge-state`
serialization:

- **Stage-0 HLE boot verification:** `boot.rs` was tested first against `cc65`'s public `bootldr.s`
  encrypted test vector, confirming exact 50-byte decryption into `$0200` and exact cartridge
  counter positioning. Running real cartridges quickly revealed that multi-frame commercial loaders
  also update ZP `($05:$06)` and call `$FE00` (block select) and `$FE4A` (decrypt next frame), so
  both HLE traps were added while `MAPCTL` bit 2 leaves boot ROM mapped ([Built-in HLE boot loader](hw/boot.md)).
- **Hardware self-test and playtesting bugs caught:**
  - *`SPRSYS.LEFTHAND` (`$FC92` bit 3) D-pad inversion:* Running the *Lynx II Production Test
    Program* and portrait titles showed that setting `SPRSYS.LEFTHAND` swaps `Up`↔`Down` (bits 7↔6)
    and `Left`↔`Right` (bits 5↔4) inside Suzy's `JOYSTICK` (`$FCB0`) readback while leaving action
    and option buttons unchanged. Fixing `Suzy::peek_joystick()` and correcting the 90° CCW/CW
    D-pad transform in `Input::rotated()` resolved directional controls across both landscape and
    portrait titles.
  - *Audio DC offset and Lynx II `MSTEREO` polarity:* Inspecting WAV captures and the Lynx II
    hardware test verified that `MSTEREO` bits are active-high disables (0 = enabled) and that
    unipolar/DC-shifted LFSR output benefits from tick-weighted box filtering plus a deterministic
    ~15 Hz integer DC-blocking high-pass filter.
  - *Handheld screen aspect ratio:* Setting `own_screen: true` in `apps/lynxemu` gave standalone
    mode the Lynx's native `160:102` (landscape) / `102:160` (portrait) aspect ratio by default.

### 3. Bit-exact optimization round

Initial whole-app profiling showed `lynxemu` using ~11.1% of a CPU core (~1.2–1.6 ms/frame
headless) because Mikey stepped on every 4-tick bus cycle and Suzy re-checked per-pixel branches
inside the sprite blitter. Three optimization rounds (event-driven lazy Mikey catch-up,
`forge-6502` `Bus::program` + `Cpu::waiting`/`pass_waits`, and specialized Suzy sprite loops)
brought headless frame time down 2.6×–4.5× and whole-app CPU usage to 4.8%. Two real bugs were
caught during verification before landing:

- Lazy Mikey catch-up initially woke `cpu_sleep` only inside the borrow-out branch, causing a
  frame hash mismatch on two games; checking `irq_pending` unconditionally and re-checking
  `cpu_sleep` after `flush_mikey()` restored 100% bit-exact agreement.
- Calling `Cpu::waiting()` on every backward branch regressed tight counting loops (`DEX; BNE`) on
  one game (`420 → 476 µs/frame`); caching the last rejected loop PC (`rejected_loop_pc`)
  eliminated the regression.

## What this can show, and what it cannot

- **What it can show:** Each module behaves according to the cited public documents and unit tests,
  runs deterministically across repeated runs and savestate reloads, and matches the initial
  cycle-by-cycle implementation bit-for-bit after optimization.
- **What it cannot show:** Behavior not covered by public specs (such as exact Suzy bus-steal
  cycles, `ALGO3` edge cases, or analog LCD/audio characteristics) has not been measured on real
  Atari Lynx silicon yet. No game has been played to its ending yet.
- **What games do:** Published results and screenshots live in the
  [compatibility database](https://emuforge.org/emulators/lynxemu/compatibility/), not in these
  pages.
