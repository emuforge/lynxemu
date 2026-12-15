# Performance

`lynxemu` keeps its core fast through event-driven scheduling and specialized inner loops while
preserving **bit-exact** RAM, video, and audio output compared to stepping every 4 MHz CPU cycle
eagerly. Every shortcut is safe Rust (`#![forbid(unsafe_code)]`), needs no threads, performs no
per-frame heap allocations, and never recognises a named game.

## How the core is kept cheap

| What is done | Why the result is the same |
|---|---|
| **Event-driven lazy Mikey catch-up, power-of-two timer shifts, and `CPUSLEEP` coalescing.** Plain RAM accesses (`$0000–$FBFF`) only add `4` ticks to `pending_ticks` instead of stepping Mikey on every cycle. Mikey flushes only when `pending_ticks >= next_event` (earliest active timer/audio borrow-out or 48 kHz audio sample boundary) or on any `$FC00–$FFFF` register access. `Timer::step` and `AudioChannel::step` compute prescaler clocks via bit shifts (`1 << (clk + 4)`) instead of runtime division, and `run_frame` coalesces consecutive quiet 64-tick chunks strictly before `next_event` during `CPUSLEEP` while keeping event-crossing chunks at exact 64-tick granularity. | Nothing below `$FC00` can observe Mikey timers, scanout, audio, or IRQs, and every Mikey prescaler period (`16..=1024`) is an exact power of two. Coalesced `CPUSLEEP` chunks contain zero timer/audio/IRQ events, so stepping them together matches 64-tick stepping bit-for-bit. Verified by the 200-case randomized Mikey test and the 64-case randomized `CPUSLEEP` coalescing test in `crates/lynxemu-core/src/lib.rs`. |
| **Instruction fetch fast path (`Bus::program` / `Bus::read_known`).** For opcodes in `$0200–$FBFD`, `LynxBus` supplies a 3-byte window directly from RAM so `forge-6502` avoids full address-decode dispatch on every opcode and operand byte. | Code in `$0200–$FBFD` lies strictly above the stack (`$0100–$01FF`) and below I/O (`$FC00–$FFFF`), so instruction and operand fetches always read plain RAM before any write occurs; `read_known` still accounts for the exact 4 master ticks per bus cycle. |
| **Idle wait-loop skipping (`Cpu::waiting` / `Cpu::pass_waits`).** When the CPU jumps backward to a polling loop with no IRQ pending, `forge-6502` checks whether the loop only polls RAM or Suzy `JOYSTICK`/`SWITCHES` (`$FCB0–$FCB1`) without side effects, and skips ahead in whole loop passes up to `ticks_until_irq_or_frame() - 1`. A `rejected_loop_pc` cache avoids re-analyzing non-wait counting loops (`DEX; BNE`) on every iteration. | Neither RAM nor frame-latched inputs change until an IRQ or frame boundary arrives; leaving at least the final pass before the event ensures the wake-up instruction and interrupt latency execute cycle-for-cycle identically. |
| **Cached Mikey stereo mixing and constant-mix box-filter shortcut.** Per-channel left/right stereo contributions are recomputed only when an audio channel's output or `ATTENREG`/`MPAN`/`MSTEREO` changes, and accumulated with tick weights over each 48 kHz sample window. When `(audio_cur_l, audio_cur_r)` remains constant across a 48 kHz window (`!audio_mix_varied`), the box filter skips the two 64-bit signed divisions and feeds `(audio_cur_l, audio_cur_r)` directly into the DC-blocking high-pass filter (while still maintaining exact savestate accumulators and forcing the exact division on any mid-window write or mid-window savestate load). | When mix levels are constant over `d` ticks, `(L * d) / d == L` and `(R * d) / d == R` identically, and the DC blocker runs on every emitted sample identically. Verified by `tests::mikey_constant_mix_audio_shortcut_handles_mid_window_writes_and_state_reload` and debug invariants across the 200-case randomized Mikey test. |
| **Specialized Suzy sprite loops and hoisted LCD scanout (`Mikey::on_hblank`).** `Suzy::paint_sprites` uses a buffered `u32` MSB-first bit reader, skips off-screen vertical lines before decoding pixel runs, clips each horizontal span once to `0..160` (breaking early past the far screen edge), fills aligned byte pairs via `slice::fill` for video-only, `BACKGROUND`+collide, and `NORMAL`+collide sprites on flat disjoint buffers, and takes a clipped 1:1 unscaled fast path (`cur_hsiz == 0x0100`, `h_init < 0x0100`) that skips per-pixel accumulator math. `Mikey::on_hblank` slices the 80-byte source scanline and 160-pixel RGBA destination row once per line (falling back cleanly on wrapping `video_dma_addr`). | Every fast path matches pixel-by-pixel `plot_pixel` and wrapping scanout bit-for-bit on video RAM, collision RAM, `fred`/`EVER_ON` depository bytes, and `pending_ticks`; overlapping `vidbas`/`collbas` and wrapping buffers fall back to the exact general path. Verified by `suzy::tests::fill_video_span_and_collide_span_match_pixel_by_pixel_for_all_subranges`, `suzy::tests::suzy_unscaled_and_scaled_fast_paths_match_reference_plot_pixel`, and `tests::mikey_on_hblank_fast_slices_match_wrapping_normal_flipped_and_dma_off`. |

### How equivalence was checked

After each optimization round, a baseline build of `lynxemu-dev` (from before the optimization) and
the optimized build were compared over 300 frames across five titles (*Batman Returns*, *California
Games*, *Klax*, *Blue Lightning*, and *Block Out*):

- `lynxemu-dev run` checked that cumulative `pic` (RGBA framebuffer), `snd` (48 kHz stereo PCM),
  and final `ram` (64 KiB) FNV-1a hashes matched **bit-for-bit** on every title.
- `lynxemu-dev reload` saved state at frame 150, loaded into a fresh console, and confirmed
  identical RAM, picture, and audio through frame 300.
- `cargo test --workspace` passed all 16 `lynxemu-core` unit tests (including the 200-case
  randomized lazy-vs-eager Mikey test, 64-case `CPUSLEEP` coalescing test, constant-mix audio
  mid-window write/reload test, `on_hblank` normal/flipped/wrapping test, and Suzy span-fill and
  1:1/scaled reference differential tests), plus 2 `lynxemu` app tests and 2 `lynxemu-lab` tests.
- **Pass 2 clean A/B check (`445b1e0` vs `2a358f9`, 2,000 frames each):** all **12 / 12** diverse
  3D, scaling, scrolling, and sprite-heavy Atari Lynx titles matched **bit-for-bit** on cumulative
  per-frame `pic` and `snd` hashes, final `ram` hash, `scbs`, and `rom_reads`, and passed mid-run
  `lynxemu-dev reload` (0 diffs).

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

### Pass 2: Suzy span clipping / byte-pair fills / 1:1 path, Mikey shifts & constant-mix audio, `CPUSLEEP` coalescing, and `on_hblank` slices (`445b1e0` -> `2a358f9`)

Measured on an **AMD Ryzen 9 5950X** (Linux x86-64, release build, `taskset -c 4`, 3 alternating
rounds on an idle CPU, self-check noise floor `1.001x`, 2026-12-14) running `lynxemu-dev run` for
2,400 frames per title across 12 diverse 3D, scaling, scrolling, and sprite-heavy Atari Lynx titles:

| Game | Before (`445b1e0`, µs/f) | After (`2a358f9`, µs/f) | Speedup |
|---|---:|---:|---:|
| *Toki* | 526.0 | 213.2 | 2.467× |
| *S.T.U.N. Runner* | 294.3 | 232.5 | 1.266× |
| *Shadow of the Beast* | 190.6 | 164.0 | 1.162× |
| *Warbirds* | 532.9 | 461.0 | 1.156× |
| *Chip's Challenge* | 402.0 | 356.1 | 1.129× |
| *RoadBlasters* | 177.2 | 161.5 | 1.097× |
| *California Games* | 591.4 | 550.0 | 1.075× |
| *Todd's Adventures in Slime World* | 411.6 | 383.1 | 1.074× |
| *Blue Lightning* | 259.7 | 246.5 | 1.054× |
| *Ninja Gaiden* | 128.7 | 122.6 | 1.050× |
| *Rygar* | 152.1 | 147.5 | 1.031× |
| *Steel Talons* | 199.5 | 194.2 | 1.027× |

Across all 12 titles, Pass 2 delivered a universal win (12/12 positive, 0 regressions): **1.027×**
min, **1.086×** median, **1.177×** geometric mean (`-15.00%` frame time, `0.8500×` of `445b1e0`),
**2.467×** max, with **-17.24%** fewer retired instructions (`perf stat -e instructions:u`
geometric mean). Peak wins come from Suzy sprite-fill, 1:1 unscaled, and `CPUSLEEP`-heavy workloads
(*Toki* 2.47×, *S.T.U.N. Runner* 1.27×, *Shadow of the Beast* 1.16×, *Warbirds* 1.16×, *Chip's
Challenge* 1.13×), with steady +2.7% to +8.9% gains across the remaining titles.

**What this does not show:** performance on low-power ARM or older x86 hardware (not yet measured),
or long multi-minute gameplay profiles.

To measure again:

```
cargo build --release -p lynxemu-dev
target/release/lynxemu-dev run GAME.lnx 300
```
