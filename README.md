<p align="center">
  <img src="assets/logo/lynxemu-text.svg" alt="lynxemu" width="420">
</p>

An Atari Lynx emulator core in Rust, part of [emuforge](https://emuforge.org),
written from scratch from public hardware documentation and tests. **It needs no file
but the game:** lynxemu includes its own HLE stage-0 cartridge boot loader.

It is new: `docs/status.md` says what works, and `ROADMAP.md` what comes next.

- **Documentation:** <https://emuforge.org/emulators/lynxemu/docs/>
- **What games do on it:** <https://emuforge.org/emulators/lynxemu/compatibility/>
- **All-in-one app:** [emuforge](https://emuforge.org/frontend/) runs lynxemu and every other emuforge core on Linux, macOS, Windows, Android, and iOS.
- **Self-hosted library:** [emuserver](https://emuforge.org/server/) serves your games in any browser, streams from your server, and syncs saves with the emuforge app.
- **In the browser:** [wasmemu](https://emuforge.org/web/) embeds the lynxemu WebAssembly core on websites and web apps via hosted `stable` and `nightly` channels.
- **To help,** with an agent or without, start from the
  [harness](https://github.com/emuforge/harness).

lynxemu builds on the work of others, which `ATTRIBUTION.md` credits. You need your
own games. None are here, and please do not ask for any.

MPL-2.0 (`COPYING`).
