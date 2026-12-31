# Development

You need the Rust toolchain named in `rust-toolchain.toml` (Rust 1.90+, edition 2024).

```sh
cargo build --release
cargo test --workspace
tools/check.sh          # everything CI runs; run before every push
tools/check.sh clippy   # one check only: format, clippy, tests, bins, licenses, or markdown
```

`tools/check.sh` also uses two tools:

```sh
cargo install --locked cargo-deny
cargo install --locked --git https://github.com/emuforge/forge forge-docs
```

## Building apps and cores

```sh
# Standalone app (default features: activity, lcd, refresh)
cargo build --release -p lynxemu
target/release/lynxemu GAME.lnx          # accepts .lnx, .lyx, .o, or .zip

# Pure core app without optional LCD or refresh extras
cargo build --release -p lynxemu --no-default-features

# Dual-export libretro + forge-c core (target/release/liblynxemu_libretro.so / .dylib / .dll)
cargo build --release -p lynxemu-libretro

# WebAssembly core (target/wasm32-unknown-unknown/release/lynxemu_wasm.wasm)
cargo build --release -p lynxemu-wasm --target wasm32-unknown-unknown
```

For full controls, settings, and platform packaging details, see [Using lynxemu](using.md) and
[Releasing](releasing.md).

## Headless developer CLI (`lynxemu-dev`)

`apps/lynxemu-dev` runs the core headless for timing, determinism checks, screenshots, WAV capture,
and hardware diagnostics. It only reads games and never modifies them.

```sh
cargo build --release -p lynxemu-dev

target/release/lynxemu-dev run GAME.lnx 300                      # time (us/frame), hashes (pic, snd, ram), SCB & ROM read counts
target/release/lynxemu-dev core GAME.lnx 300                     # alias of run for core benchmark output
target/release/lynxemu-dev verify GAME.lnx 300                   # runs two instances side by side and checks bit-exact determinism
target/release/lynxemu-dev reload GAME.lnx 300                   # saves at frame 150, reloads into a fresh core, compares through 300
target/release/lynxemu-dev shot GAME.lnx 300 out.ppm [JOY] [SW]  # writes rotated RGB PPM screenshot (optional hex button masks)
target/release/lynxemu-dev wav GAME.lnx 300 out.wav              # writes 48 kHz stereo PCM WAV + DC/RMS/peak stats
target/release/lynxemu-dev diag GAME.lnx 300                     # prints CPU, Mikey timers/LCD/IRQ, Suzy, and palette state
target/release/lynxemu-dev trace GAME.lnx [START] [END]          # logs HLE boot calls ($FE00/$FE4A), MAPCTL changes, and PC trace
target/release/lynxemu-dev dump GAME.lnx 300 [ADDR_HEX] [LEN]    # hex-dumps 64 KiB RAM at frame N
target/release/lynxemu-dev audio-scan GAME.lnx 300               # scans audio peaks, non-zero frames, and $FD20..$FD50 RAM refs
target/release/lynxemu-dev inspect GAME.lnx 300                  # audio channel registers, timers, and $FCB0/$FC92 RAM references
```

### Comparing two builds

Any optimization or refactor must keep RAM, video, and audio bit-for-bit identical. Keep a baseline
binary outside the repository and compare `run` hashes (`pic`, `snd`, `ram`) and `us` per frame
between the baseline and new build, plus run `reload` to verify savestate round-trips
([Performance](performance.md)).

## The compatibility lab (`lynxemu-lab`)

`apps/lynxemu-lab` runs unattended compatibility sweeps and playtest sessions through forge's
`forge-sweep`. It only reads games and runs only titles listed in `apps/lynxemu-lab/games.tsv`.

```sh
cargo build --release -p lynxemu-lab

target/release/lynxemu-lab sweep FOLDER --jobs 8 --out DIR       # runs each game for 60 simulated seconds in its own process
target/release/lynxemu-lab summary --out DIR                     # counts outcomes by stage and cause
target/release/lynxemu-lab steady GAME.lnx --seconds 30          # checks determinism and mid-run savestate reload
target/release/lynxemu-lab identify FILE                         # prints payload SHA-1 used by games.tsv
```

What identifies a game is `lynxemu_core::lab::identify`: the lowercase SHA-1 digest of the ROM
payload with any 64-byte `.lnx` header stripped so `.lnx` and `.lyx` dumps of the same cartridge
share one ID.

## Hardware tests and invariants

`cargo test --workspace` runs unit and integration tests for:

- `forge-6502` `Variant::Cmos65sc02` instructions and addressing modes (in `forge`),
- stage-0 HLE decryption against `cc65`'s public `bootldr.s` test vector (`boot.rs`),
- Suzy 16x16 multiply, 32/16 divide, packed/literal sprite blitting, and `SPRSYS.LEFTHAND` D-pad
  swapping (`lib.rs`, `suzy.rs`),
- Mikey timers, audio LFSR/stereo mixing, and a 200-case randomized lazy-vs-eager catch-up
  invariant test (`mikey.rs`),
- Microwire EEPROM read/write/erase commands (`eeprom.rs`),
- SHA-1 title identification and orientation helpers (`lab.rs`, `input.rs`),
- `games.tsv` format validation and lab button mapping (`apps/lynxemu-lab`).

## Documentation

Every page in `docs/` is validated by `forge-docs check .` (part of `tools/check.sh`) following
[the harness documentation guide](https://github.com/emuforge/harness/blob/main/guides/documentation.md).
Local Rust API documentation can be built with `cargo doc --workspace --no-deps --open`.
