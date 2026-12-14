# Performance

`lynxemu` keeps its core fast through event-driven scheduling and specialized inner loops while
preserving **bit-exact** RAM, video, and audio output compared to stepping every 4 MHz CPU cycle
eagerly. Every shortcut is safe Rust (`#![forbid(unsafe_code)]`), needs no threads, performs no
per-frame heap allocations, and never recognises a named game.

## How the core is kept cheap

| What is done | Why the result is the same |
|---|---|
| **Event-driven lazy Mikey catch-up.** Plain RAM accesses (`$0000–$FBFF`) only add `4` ticks to `pending_ticks` instead of stepping Mikey on every cycle. Mikey flushes only when `pending_ticks >= next_event` (earliest active timer/audio borrow-out or 48 kHz audio sample boundary) or on any `$FC00–$FFFF` register access. | Nothing below `$FC00` can observe Mikey timers, scanout, audio, or IRQs. Active-timer and active-audio bitmasks skip disabled/linked channels when computing `next_event`, and non-borrowing timers advance in O(1) arithmetic. A 200-case randomized test in `crates/lynxemu-core/src/mikey.rs` compares lazy batched stepping against 4-tick eager stepping across timers, linked chains, audio, LCD scanout, and IRQs and requires identical state, framebuffer, and audio samples. |
| **Instruction fetch fast path (`Bus::program` / `Bus::read_known`).** For opcodes in `$0200–$FBFD`, `LynxBus` supplies a 3-byte window directly from RAM so `forge-6502` avoids full address-decode dispatch on every opcode and operand byte. | Code in `$0200–$FBFD` lies strictly above the stack (`$0100–$01FF`) and below I/O (`$FC00–$FFFF`), so instruction and operand fetches always read plain RAM before any write occurs; `read_known` still accounts for the exact 4 master ticks per bus cycle. |
| **Idle wait-loop skipping (`Cpu::waiting` / `Cpu::pass_waits`).** When the CPU jumps backward to a polling loop with no IRQ pending, `forge-6502` checks whether the loop only polls RAM or Suzy `JOYSTICK`/`SWITCHES` (`$FCB0–$FCB1`) without side effects, and skips ahead in whole loop passes up to `ticks_until_irq_or_frame() - 1`. A `rejected_loop_pc` cache avoids re-analyzing non-wait counting loops (`DEX; BNE`) on every iteration. | Neither RAM nor frame-latched inputs change until an IRQ or frame boundary arrives; leaving at least the final pass before the event ensures the wake-up instruction and interrupt latency execute cycle-for-cycle identically. |
| **Cached Mikey stereo mixing.** Per-channel left/right stereo contributions are recomputed only when an audio channel's output or `ATTENREG`/`MPAN`/`MSTEREO` changes, and accumulated with tick weights over each 48 kHz sample window. | The weighted average over a sample window depends only on how many 16 MHz ticks each constant mix level was held, yielding identical 16-bit stereo samples to summing every tick individually. |
| **Specialized Suzy sprite loops.** `Suzy::paint_sprites` uses a buffered `u32` MSB-first bit reader, skips off-screen vertical lines before decoding pixel runs, jumps transparent runs in O(1), hoists the row base pointer out of the pixel loop, and dispatches to specialized video-only vs colliding `NORMAL` loops. | The pixel math, clipping, color indirection, collision buffer writes, and `SCBADR + COLLOFF` update are identical to the general per-pixel path; only redundant bounds checks, bit refills, and unused collision branches are hoisted out of the inner loop. |

### How equivalence was checked

After each optimization round, a baseline build of `lynxemu-dev` (from before the optimization) and
the optimized build were compared over 300 frames across five titles (*Batman Returns*, *California
Games*, *Klax*, *Blue Lightning*, and *Block Out*):

- `lynxemu-dev run` checked that cumulative `pic` (RGBA framebuffer), `snd` (48 kHz stereo PCM),
  and final `ram` (64 KiB) FNV-1a hashes matched **bit-for-bit** on every title.
- `lynxemu-dev reload` saved state at frame 150, loaded into a fresh console, and confirmed
  identical RAM, picture, and audio through frame 300.
- `cargo test --workspace` passed the 200-case randomized lazy-vs-eager Mikey invariant test.

## Measured speed

### Headless core (`lynxemu-dev run`, 300 frames)

Measured on an **AMD Ryzen 9 5950X** (Linux x86-64, release build, 2026-12-09) comparing the initial
cycle-by-cycle core against the optimized core (`0174ce5d9785`):

| Game | Before (µs/frame) | After (µs/frame) | Speedup |
|---|---:|---:|---:|
| *Batman Returns* | 1,648 | 412 | 4.0× |
| *California Games* | 1,148 | 440 | 2.6× |
| *Klax* | 1,351 | 300 | 4.5× |
| *Blue Lightning* | 1,290 | 314 | 4.1× |
| *Block Out* | 1,245 | 405 | 3.1× |

At ~60 Hz (16.7 ms per frame), the core takes roughly 2–3% of a single frame budget on this host
(~0.3–0.45 ms/frame).

### Whole standalone app in use

Measured with `perf stat` on the full `lynxemu` standalone app (OpenGL + PulseAudio + gamepad
polling, 300 frames = 5.0 s wall time on *Batman Returns*, AMD Ryzen 9 5950X, 2026-12-09):

| Metric | Before | After |
|---|---:|---:|
| Total CPU time (300 frames) | 574.6 ms | 243.9 ms |
| % of one CPU core | 11.1% | 4.8% |
| Retired instructions | 6.13B | 1.76B |

In the optimized build, the `lynxemu-core` itself accounts for roughly 1.2% of one CPU core; the
remaining ~3.6% is `forge-app`'s shared display, audio thread, and input loop.

**What this does not show:** performance on low-power ARM or older x86 hardware (not yet measured),
or long multi-minute gameplay profiles.

To measure again:

```
cargo build --release -p lynxemu-dev
target/release/lynxemu-dev run GAME.lnx 300
```
