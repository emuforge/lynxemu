# Atari Lynx games, with built-in boot loader

lynxemu plays Atari Lynx cartridges and homebrew straight from `.lnx`, `.lyx`, `.o`, or `.zip`
files. **There is no proprietary `lynxboot.img` boot ROM to supply:** lynxemu includes its own
built-in HLE stage-0 cartridge boot loader, so **your own game is the only file it needs**.

Builds are published for Linux (x86-64 and arm64, glibc and musl), macOS (universal), iOS (arm64),
Windows (x86-64), Android (arm64), libretro / `forge-c`, and WebAssembly. [Status](status.md) says
what is implemented and where the known gaps are.

## Where it comes from

lynxemu is our own implementation in pure Rust under MPL-2.0, written from public Atari Lynx
hardware documentation and tests rather than ported from another emulator.
[How it was made](how-it-was-made.md) and [Attribution](../ATTRIBUTION.md) describe every source
used.

## What we added

- **Built-in HLE boot loader:** Decrypts commercial stage-0 cartridge headers (`c^3 mod N`) into
  `$0200` and handles `$FE00`/`$FE4A` boot traps with no external `lynxboot.img` file
  ([Built-in HLE boot loader](hw/boot.md)).
- **Shared CMOS 65SC02 core:** `Variant::Cmos65sc02` in `forge-6502`, shared across emuforge cores
  ([CPU and memory map](hw/cpu-and-memory.md)).
- **Automatic handheld orientation and controls:** Portrait, landscape, and 180-degree screen
  rotation with automatic D-pad rotation (`Auto-Rotate D-Pad`) and live manual override
  ([Using lynxemu](using.md)).
- **Event-driven speed with bit-exact output:** Lazy Mikey catch-up, power-of-two timer shifts,
  constant-mix audio downsampling, `CPUSLEEP` coalescing, wait-loop skipping, and clipped
  byte-pair / 1:1 Suzy sprite fast paths cut headless frame time by 2.6x to 4.5x in Pass 1 and an
  additional 1.18x geometric mean (up to 2.47x on sprite-fill workloads) in Pass 2 with
  bit-identical RAM, video, and audio ([Performance](performance.md)).
- **Default-built extras and standard emuforge modes:** Optional Atari Lynx LCD color correction,
  2/3/4-frame LCD ghosting (`forge-extra-lcd`), Stereo/Mono audio and low-pass filter, optional
  `60 Hz` / `75 Hz` refresh override, plus standalone, dual-export libretro / `forge-c`,
  WebAssembly, compatibility lab, and headless developer CLI ([Features](features.md)).
