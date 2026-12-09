# Development

You need the Rust toolchain that `rust-toolchain.toml` names.

```
cargo build --release
cargo test --workspace
tools/check.sh          # everything CI runs; before every push
tools/check.sh clippy   # only one of its parts: format, clippy, tests, licenses or markdown
```

`tools/check.sh` also needs two tools:

```
cargo install --locked cargo-deny
cargo install --locked --git https://github.com/emuforge/forge forge-docs
```

## Playing

```
cargo build --release -p lynxemu
target/release/lynxemu GAME.lnx          # accepts .lnx, .lyx, .o, or .zip
target/release/lynxemu --help            # forge-app's base options, keys, and modes
```

Default controls follow emuforge's standard layout: D-pad or left stick for directions, East/South
for **A** (outer) and **B** (inner), L1/R1 for **Option 1** / **Option 2**, and Start for
**Pause**. Open the menu with `F1` or `Escape` to change **Screen Rotation** (`Auto`, `Landscape`,
`Left (90° CCW)`, `Right (90° CW)`), remap buttons, or manage savestates.

To build the libretro or WebAssembly cores:

```
cargo build --release -p lynxemu-libretro
cargo build --release -p lynxemu-wasm --target wasm32-unknown-unknown
```

## Without a window (`lynxemu-dev`)

`lynxemu-dev` runs the core headless for timing, determinism checks, screenshots, WAV capture, and
hardware diagnostics. It only reads games and never modifies them.

```
cargo build --release -p lynxemu-dev

target/release/lynxemu-dev run GAME.lnx 300                      # time (us/frame), hashes (pic, snd, ram), SCB & ROM read counts
target/release/lynxemu-dev verify GAME.lnx 300                   # runs two instances side by side and checks bit-exact determinism
target/release/lynxemu-dev reload GAME.lnx 300                   # saves at frame 150, reloads into a fresh core, compares through 300
target/release/lynxemu-dev shot GAME.lnx 300 out.ppm [JOY] [SW]  # writes rotated RGB PPM screenshot (optional hex button masks)
target/release/lynxemu-dev wav GAME.lnx 300 out.wav              # writes 48 kHz stereo PCM WAV + DC/RMS/peak stats
target/release/lynxemu-dev diag GAME.lnx 300                     # prints CPU, Mikey timers/LCD/IRQ, Suzy, and palette state
target/release/lynxemu-dev trace GAME.lnx [START] [END]          # logs HLE boot calls ($FE00/$FE4A), MAPCTL changes, and PC trace
target/release/lynxemu-dev dump GAME.lnx 300 [ADDR_HEX] [LEN]    # hex-dumps 64 KiB RAM at frame N
target/release/lynxemu-dev inspect GAME.lnx 300                  # audio channel registers, timers, and $FCB0/$FC92 RAM references
```

### Comparing two builds

Any optimization or refactor must keep RAM, video, and audio bit-for-bit identical. Keep a baseline
binary outside the repository and compare `run` hashes (`pic`, `snd`, `ram`) and `us` per frame
between the baseline and new build, plus run `reload` to verify savestate round-trips
([Performance](performance.md)).

## The lab (`lynxemu-lab`)

`lynxemu-lab` runs unattended compatibility sweeps and playtest sessions through forge's
`forge-sweep`. It only reads games and runs only titles listed in `apps/lynxemu-lab/games.tsv`.

```
cargo build --release -p lynxemu-lab

target/release/lynxemu-lab sweep FOLDER --jobs 8 --out DIR       # runs each game for 60 simulated seconds in its own process
target/release/lynxemu-lab summary --out DIR                     # counts outcomes by stage and cause
target/release/lynxemu-lab steady GAME.lnx --seconds 30          # checks determinism and mid-run savestate reload
target/release/lynxemu-lab identify FILE                         # prints payload SHA-1 used by games.tsv
```

The harness wraps these commands (`./harness library lynx FOLDER`, `./harness sweep lynxemu`,
`./harness vouch lynxemu FILE --by agent`, `./harness pack lynxemu`). What identifies a game is
`lynxemu_core::lab::identify`: the lowercase SHA-1 digest of the ROM payload with any 64-byte
`.lnx` header stripped so `.lnx` and `.lyx` dumps of the same cartridge share one ID.

## Hardware tests and invariants

`cargo test --workspace` runs unit and integration tests for:

- `forge-6502` `Variant::Cmos65sc02` instructions and addressing modes (in `forge`),
- stage-0 HLE decryption against `cc65`'s public `bootldr.s` test vector (`boot.rs`),
- Suzy 16×16 multiply, 32÷16 divide, packed/literal sprite blitting, and `SPRSYS.LEFTHAND` D-pad swapping (`lib.rs`, `suzy.rs`),
- Mikey timers, audio LFSR/stereo mixing, and a 200-case randomized lazy-vs-eager catch-up invariant test (`mikey.rs`),
- Microwire EEPROM read/write/erase commands (`eeprom.rs`),
- SHA-1 title identification and orientation helpers (`lab.rs`, `input.rs`),
- `games.tsv` format validation and lab button mapping (`apps/lynxemu-lab`).

## This documentation

It is the Markdown in `docs/`, and emuforge.org makes the pages. The harness says
[how it is written](https://github.com/emuforge/harness/blob/main/guides/documentation.md), and
`forge-docs check .` (part of `tools/check.sh`) validates every page and link. The Rust API
documentation is built locally with `cargo doc --workspace --no-deps --open`.
