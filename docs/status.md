# Status

What works today, and what does not. `ROADMAP.md` says what comes next.

`lynxemu` is a from-scratch Atari Lynx emulator in Rust (`MPL-2.0`) built on
`forge-6502` (`Variant::Cmos65sc02`) and the `forge` front-end/app crates.

## Observed results

Tested against a local No-Intro Atari Lynx collection (`108` `.lyx` / `.lnx`
images) using `lynxemu-dev` (release build, headless):

- **Stage-0 HLE boot & decryption:** `108 / 108` images decrypted and passed
  `0x15` framing verification with no external `lynxboot.img` file.
- **Rendering:** `106 / 108` images booted to non-black video output,
  including every official commercial release and prototype in the tested
  set (`A.P.B.`, `Batman Returns`, `Block Out`, `Blue Lightning`,
  `California Games`, `Chip's Challenge`, `Electrocop`, `Klax`, `Rygar`,
  `Shadow of the Beast`, `S.T.U.N. Runner`, `Todd's Adventures in Slime World`,
  `Zarlor Mercenary`, `Zaku`, and the `Lynx II Production Test Program`).
- **Gameplay, controls, audio & visual inspection:** Title screens, menus,
  controls (`SPRSYS.LEFTHAND` D-pad swapping and portrait D-pad rotation),
  and stereo audio were verified via screenshots and WAV exports on
  `Batman Returns`, `Block Out`, `Blue Lightning`, `California Games`,
  `Centipede (Proto)`, `Chip's Challenge`, `Electrocop`,
  `Gauntlet - The Third Encounter`, `Klax`, `Lynx II Production Test Program`,
  `NFL Football`, `Raiden (Beta)`, `Rygar`, `S.T.U.N. Runner`,
  `Todd's Adventures in Slime World`, and `Zarlor Mercenary`. Every commercial
  release in the 108-title set produces audio (`Centipede (Proto)` has unhooked
  prototype PCM routines). No game has been played to its ending yet.
- **Determinism & savestates:** `lynxemu-dev verify` (300 frames) and
  `lynxemu-dev reload` (save/load at frame 150, compare through frame 300)
  matched bit-for-bit across RAM, RGBA framebuffer, and 48 kHz stereo audio
  on `California Games`, `Zarlor Mercenary`, `Batman Returns`,
  `S.T.U.N. Runner`, and `Block Out`.
- **Speed:** ~0.28–0.54 ms per frame headless in `lynxemu-dev run` (~2.6×–4.5×
  faster than the initial cycle-by-cycle build with bit-exact RAM, video, and
  audio), and ~4.8% of one CPU core for the full standalone app (OpenGL +
  PulseAudio + gamepad, ~1.2% for the core itself) on *Batman Returns* over
  300 frames.
- **Front ends built:** Standalone `lynxemu`, `lynxemu-libretro`,
  `lynxemu-wasm` (`wasm32-unknown-unknown`), `lynxemu-lab`, and `lynxemu-dev`.

Two unlicensed 256 KiB `.lnx` images whose headers declare 2048-byte bank0
pages (`Mines 2 (Demo)` and `Zaku (Beta)`) did not produce visible output;
the final `Zaku` release renders normally.

## Commandments not kept yet

[What every core has to have](https://github.com/emuforge/harness/blob/main/guides/commandments.md),
and what is still missing or not yet verified in full. Take a row out when a
test shows that it is kept.

| | Missing |
|---|---|
| 1 | Edge-case Suzy hardware timing (exact bus-steal cycles, `ALGO3`, collision edge cases) and multi-console ComLynx link remain to be verified. |
| 6 | No TAS movie suite or published `lynxemu-lab` sweep on `emuforge.org` yet. |
| 7 | `lynxemu-wasm` compiles cleanly to `wasm32-unknown-unknown`, but interactive browser playback and full `test-app` desktop UI verification have not been run yet. |
| 8 | Automatic speed standard benchmark target is not in CI yet. |
