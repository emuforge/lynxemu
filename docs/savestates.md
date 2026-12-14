# Savestates

lynxemu supports deterministic full-machine savestates for Atari Lynx cartridges and BLL homebrew,
exposed through `Lynx::save_state` and `Lynx::load_state` (`crates/lynxemu-core/src/lib.rs`). The
standalone app provides ten slots per game (`F2` save, `F4` load, `F6`/`F7` select slot) with
thumbnail images, rewind buffering, and `--state N|FILE` boot support.

## File format and sections

When written to disk by `forge-app`, raw core state bytes are wrapped by `forge_state::pack`:

- **Magic:** 8-byte header `EMUFORG\x01`.
- **Wrapper section:** `FILE` (version 1) containing the emulator name (`"lynxemu"`), the game's
  payload SHA-1 ID, and a 64-bit FNV-1a checksum of the raw core payload.
- **Core payload:** Uncompressed little-endian unpadded `forge-state` stream framed into nested
  sections starting with top-level `LYNX`:

| Order | Tag | Nesting | Version | Owning crate | Contents |
|---|---|---|---|---|---|
| 1 | `LYNX` | Top-level | 1 | `lynxemu-core` | Outer machine container; wraps sections 2 through 6 plus 64 KiB `ram`, `rom_access_count`, and `master_ticks` |
| 2 | `6502` | Inside `LYNX` | 1 | `forge-6502` | 65SC02 registers (`A`, `X`, `Y`, `S`, `PC`, `P`), pending IRQ/NMI flags, `WAI`/`STP` state, and `Variant::Cmos65sc02` tag |
| 3 | `MIKY` | Inside `LYNX` | 1 | `lynxemu-core` | All 8 timers (`TIM0..7`), all 4 audio channels (`AUD0..3`), `ATTENREG0..3`, `MPAN`, `MSTEREO`, `irq_pending`, `SYSCTL1`, `IODIR`/`IODAT`, ComLynx UART TX/RX state, `DISPCTL`, `PBKUP`, `DISPADR`, `video_dma_addr`, green/blue-red palette registers, `MAPCTL`, `cpu_sleep`, `frame_complete`, audio phase/box-filter/DC-filter accumulators, `frame_count` |
| 4 | `SUZY` | Inside `LYNX` | 1 | `lynxemu-core` | All sprite geometry/SCB pointers (`TMPADR`, `TILTACUM`, `HOFF`, `VOFF`, `VIDBAS`, `COLLBAS`, `VIDADR`, `COLLADR`, `SCBNEXT`, `SPRDLINE`, `HPOSSTRT`, `VPOSSTRT`, `SPRHSIZ`, `SPRVSIZ`, `STRETCH`, `TILT`, `SPRDOFF`, `SPRVPOS`, `COLLOFF`, `VSIZACUM`, `HSIZOFF`, `VSIZOFF`, `SCBADR`, `PROCADR`), math registers (`MATHA..MATHP`), `SPRCTL0..1`, `SPRCOLL`, `SPRINIT`, pen indirection table, `SUZYBUSEN`, `SPRGO`, `SPRSYS`, `pending_ticks`, `scbs_drawn` |
| 5 | `CART` | Inside `LYNX` | 1 | `lynxemu-core` | Cartridge shift register (`shift_reg`), intra-block ripple counter (`counter`), `strobe`, `audin`, plus nested `EEPR` section |
| 6 | `EEPR` | Inside `CART` | 1 | `lynxemu-core` | Microwire EEPROM variant tag (`93C46`..`93C86` or none), 8-bit/16-bit mode flag, EEPROM data array, and serial protocol state (`cs`, `clk`, `phase`, `bits`, `count`, `opcode`, `address`, `read_word`, `read_bits_left`, `out`, `writable`) |

Not stored in savestates: the current frame's latched `Input`, the transient `audio_samples`
output buffer, derived RGBA display buffers, and the read-only cartridge ROM data (the matching
game must already be loaded).

## Save and load protocol

- **Saving:** `Lynx::save_state` runs at a clean frame boundary (after `bus.flush_mikey()` has
  applied all batched 16 MHz ticks) and emits the nested `LYNX` stream.
- **Loading (atomic clone-and-swap):**
  1. In the standalone app, `forge_state::unpack` checks `EMUFORG\x01`, emulator ID (`"lynxemu"`),
     matching game ID, and FNV-1a checksum before calling `Lynx::load_state`.
  2. `Lynx::load_state` clones `self` into a temporary `copy` and deserializes into the clone so
     corrupt, truncated, or incompatible streams never mutate the live console.
  3. On load, `Eeprom` validates the `EepromKind` tag and resizes its data buffer accordingly;
     `Mikey` rebuilds cached RGB palette and stereo mix tables.
  4. Only when `io.failed()` is `None` does `*self = copy` commit. In `apps/lynxemu`, the audio
     low-pass state (`lowpass_prev`) and optional `FrameBlender` ghosting history are reset cleanly.

## Versioning and compatibility rules

- **Section versions:** Every section (`LYNX`, `6502`, `MIKY`, `SUZY`, `CART`, `EEPR`) is currently
  version 1. Future field additions append fields at the end of the affected section under a
  higher version number while retaining backward-compatible loading of version 1.
- **Verification:** `lynxemu-dev reload`, `lynxemu-lab steady`, and unit tests in
  `crates/lynxemu-core/src/lib.rs` verify bit-identical continuation across save/load boundaries.

## Limitations

- **EEPROM inside `EEPR`:** Because `EEPR` captures in-memory Microwire EEPROM contents and active
  serial protocol state, loading an older savestate rolls back in-memory EEPROM bytes until the
  next save.
- **Front-end extra state:** `Screen Rotation`, `Auto-Rotate D-Pad`, `LCD Color Correction`,
  `LCD Ghosting` frame history, `Audio Output` / `Audio Low-Pass Filter`, and `Refresh Rate
  Override` live in `apps/lynxemu` rather than inside the core savestate.
