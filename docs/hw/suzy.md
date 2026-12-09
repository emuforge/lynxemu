# Suzy (`$FC00–$FCFF`)

Suzy is the 16 MHz graphics and math coprocessor, plus the hardware interface for the joypad
(`$FCB0`), console switches (`$FCB1`), and cartridge data ports (`$FCB2–$FCB3`).

## Register map (`$FC00–$FCFF`)

| Address | Name | Purpose |
|---|---|---|
| `$FC00–$FC03` | `TMPADR`, `TILTACUM` | Temporary working address and tilt accumulator |
| `$FC04–$FC07` | `HOFF`, `VOFF` | Signed 16-bit viewport horizontal/vertical origin offsets |
| `$FC08–$FC0B` | `VIDBAS`, `COLLBAS` | 16-bit RAM base addresses of 4bpp video buffer and collision buffer |
| `$FC0C–$FC0F` | `VIDADR`, `COLLADR` | Working scanline pointers in video and collision buffers |
| `$FC10–$FC17` | `SCBNEXT`, `SPRDLINE`, `HPOSSTRT`, `VPOSSTRT` | Active SCB pointer, sprite data pointer, and signed start coordinates |
| `$FC18–$FC1F` | `SPRHSIZ`, `SPRVSIZ`, `STRETCH`, `TILT` | 8.8 fixed-point horizontal/vertical scale, per-line stretch, and horizontal tilt |
| `$FC20–$FC27` | `SPRDOFF`, `SPRVPOS`, `COLLOFF`, `VSIZACUM` | Line byte offset, current V position, collision depository offset, V scale accumulator |
| `$FC28–$FC2F` | `HSIZOFF`, `VSIZOFF`, `SCBADR`, `PROCADR` | Scale rounding offsets (default `$007F`), current SCB address, working address |
| `$FC52–$FC57` | `MATHD`, `MATHC`, `MATHB`, `MATHA`, `MATHP`, `MATHN` | Hardware multiply operands (`AB`, `CD`) and divide divisor (`NP`) / quotient (`ABCD`) |
| `$FC60–$FC63` | `MATHH`, `MATHG`, `MATHF`, `MATHE` | 32-bit multiply product / divide dividend (`EFGH`) |
| `$FC6C–$FC6F` | `MATHM`, `MATHL`, `MATHK`, `MATHJ` | 32-bit multiply accumulator / divide remainder (`JKLM`) |
| `$FC80–$FC83` | `SPRCTL0`, `SPRCTL1`, `SPRCOLL`, `SPRINIT` | SCB control bytes and initialization register |
| `$FC88–$FC89` | `SUZYHREV`, `SUZYSREV` | Hardware/software revision (`0x01` / `0xFF`) |
| `$FC90` | `SUZYBUSEN` | Bit 0 enables Suzy DMA bus access |
| `$FC91` | `SPRGO` | Bit 0 triggers SCB list painting; bit 2 enables `EVER_ON` collision tracking |
| `$FC92` | `SPRSYS` | Write: math sign/accumulate, `VSTRETCH`, `LEFTHAND`, `NO_COLLIDE`, `SPRITETOSTOP`; Read: math/sprite status flags |
| `$FCB0` | `JOYSTICK` | Active-high D-pad and buttons (swapped when `SPRSYS.LEFTHAND` is set) |
| `$FCB1` | `SWITCHES` | Bit 0: `Pause` button |
| `$FCB2–$FCB3` | `RCART0`, `RCART1` | Cartridge `BANK0` / `BANK1` sequential data ports (also clock ripple counter & EEPROM) |

## Hardware math (`$FC52–$FC6F`)

Writing the low byte of any 16-bit math operand pair (`MATHD`, `MATHB`, `MATHP`, `MATHH`,
`MATHF`, `MATHM`, `MATHK`) clears its matching high byte to `$00`.

- **16×16 multiply:** Writing **`MATHA` (`$FC55`)** multiplies `AB × CD` into 32-bit `EFGH`
  (`$FC63–$FC60`). When `SPRSYS` bit 7 (`SIGNMATH`) is set, operands are converted via two's
  complement and the result sign is tracked (`sign_ab ^ sign_cd`). When `SPRSYS` bit 6
  (`ACCUMULATE`) is set, `EFGH` is added into 32-bit `JKLM` (`$FC6F–$FC6C`), setting
  `MATHWARNING` and `MATHCARRY` on overflow.
- **32÷16 divide:** Writing **`MATHE` (`$FC63`)** divides unsigned 32-bit `EFGH` by 16-bit `NP`
  (`$FC57–$FC56`), storing the quotient in `ABCD` (`$FC55–$FC52`) and remainder in `JKLM`.
  Dividing by zero writes `$FFFFFFFF` to `ABCD`, `0` to `JKLM`, and sets `MATHWARNING` and
  `MATHCARRY`.

## Sprite blitter (SCB engine)

Writing bit 0 of `SPRGO` (`$FC91`) with `SUZYBUSEN` (`$FC90`) bit 0 set walks the linked list of
**Sprite Control Blocks (SCBs)** in RAM starting from `SCBNEXT` (`$FC10–$FC11`) until
`SCBNEXT & $FF00 == 0`:

### Example: painting one SCB step by step

1. **Header fetch:** Suzy latches `SCBADR = SCBNEXT` and reads `SPRCTL0`, `SPRCTL1`, `SPRCOLL`,
   `SCBNEXT`, `SPRDLINE`, `HPOSSTRT`, and `VPOSSTRT`. If `SPRCTL1` bit 2 (`SKIP_SPRITE`) is set,
   Suzy advances immediately to `SCBNEXT`.
2. **Optional reloads:** `SPRCTL1` bits `5..4` (`RELOAD_DEPTH`) reload `SPRHSIZ`/`SPRVSIZ` (depth ≥ 1),
   `STRETCH` (depth ≥ 2), and `TILT` (depth = 3). If `SPRCTL1` bit 3 (`REUSE_PALETTE`) is clear,
   Suzy loads up to 8 packed nibbles into the 16-entry pen-indirection table (`pen_index`).
3. **Quadrant loop:** Starting from the quadrant selected by `SPRCTL1` bits `1..0`, Suzy draws up
   to four quadrants counter-clockwise (`DR → UR → UL → DL`), reversing H/V step directions per
   quadrant and advancing `SPRDLINE` by each line's leading `offset` byte until `offset == 0`
   (end of sprite) or `offset == 1` (advance to next quadrant).
4. **Line decoding (`1–4 bpp`):**
   - *Literal* (`SPRCTL1` bit 7 = `1`): reads `bpp`-bit pen indices straight from the line's
     MSB-first bitstream.
   - *Packed / RLE* (`SPRCTL1` bit 7 = `0`): each packet starts with a 1-bit type (`0` = packed
     run of one index, `1` = literal run) and a 4-bit count (`count + 1` pixels; header byte `0`
     ends the line).
5. **Scaling, stretch & tilt:** Horizontal pixels repeat via an 8.8 fixed-point accumulator
   (`HSIZOFF` + `SPRHSIZ`); vertical lines repeat via `VSIZACUM` (`VSIZOFF` + `SPRVSIZ`), applying
   `STRETCH` to `SPRHSIZ` and `TILT` to the line's starting X coordinate on each screen line.
6. **Sprite types & collisions:** Each pixel maps through `pen_index[raw]` and writes to `VIDBAS`
   (80 bytes/row, 2 pixels/byte) and `COLLBAS` (unless `SPRCOLL` bit 5 or `SPRSYS` bit 5 disables
   collisions) according to `SPRCTL0` bits `2..0`:

| Type | Name | Transparent pen(s) | Writes video | Collides |
|---:|---|---|---|---|
| 0 | `BACKGROUND_SHADOW` | None | Yes | Pen `$E` only |
| 1 | `BACKGROUND_NO_COLL` | None | Yes | No |
| 2 | `BOUNDARY_SHADOW` | `$0` | Yes | Except `$0` and `$E` |
| 3 | `BOUNDARY` | `$0` | Yes | Except `$0` |
| 4 | `NORMAL` | `$0` | Yes | Except `$0` |
| 5 | `NON_COLLIDABLE` | `$0` | Yes | No |
| 6 | `XOR_SHADOW` | `$0` | XOR with framebuffer | Except `$0` and `$E` |
| 7 | `SHADOW` | `$0` | Yes | Except `$0` and `$E` |

7. **Collision depository:** When collisions are enabled for the SCB, Suzy writes the highest
   collided sprite ID (or bit 7 cleared when `EVER_ON` is enabled and any pixel was visible on
   screen) to `SCBADR + COLLOFF`.

## Joypad, switches, and `SPRSYS.LEFTHAND`

| Register | Bit 7 | Bit 6 | Bit 5 | Bit 4 | Bit 3 | Bit 2 | Bit 1 | Bit 0 |
|---|---|---|---|---|---|---|---|---|
| `JOYSTICK` (`$FCB0`) | `Up` | `Down` | `Left` | `Right` | `Option 1` | `Option 2` | `B` | `A` |
| `SWITCHES` (`$FCB1`) | — | — | — | — | — | — | — | `Pause` |

When a game sets **`SPRSYS` (`$FC92`) bit 3 (`LEFTHAND`)** (used for left-handed 180° flip mode
and several portrait titles), Suzy hardware swaps **`Up`↔`Down` (bits 7↔6)** and
**`Left`↔`Right` (bits 5↔4)** on `JOYSTICK` reads while leaving `Option 1`, `Option 2`, `B`, and `A`
unchanged.

## Sources and guesses

- **Sources:** Epyx / Atari Lynx hardware docs, `cc65` `lynx.inc` and `sp65/lynxsprite.c`, and
  *Lynx II Production Test Program* verification of `SPRSYS.LEFTHAND`.
- **Guesses / simplifications:** Sprite painting executes synchronously on `SPRGO` with an
  approximate `pending_ticks` hold (`16 + 4 × pixels` ticks) rather than cycle-interleaved bus
  stealing; `SPRSYS` read bits `MATHWORKING` and `SPRITEWORKING` always read `0` after the
  triggering write returns; `ALGO3` edge cases and runaway cyclic SCB chains are not yet measured
  against real silicon.
