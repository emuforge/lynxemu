# Suzy (`$FC00–$FCFF`)

Suzy is the 16 MHz graphics and math coprocessor, plus the interface to the joypad (`$FCB0`),
console switches (`$FCB1`), and cartridge data ports (`$FCB2–$FCB3`).

## Hardware Math (`$FC52–$FC6F`)

- **Multiply:** Writing `MATHA` (`$FC55`) multiplies 16-bit `AB` × `CD` into 32-bit `EFGH`
  (`$FC63–$FC60`), supporting signed conversion (`SPRSYS.SIGNMATH`) and 32-bit accumulation into
  `JKLM` (`SPRSYS.ACCUMULATE`).
- **Divide:** Writing `MATHE` (`$FC63`) divides unsigned 32-bit `EFGH` by 16-bit `NP` (`$FC57–$FC56`),
  storing the quotient in `ABCD` and remainder in `JKLM` (divide by zero yields `$FFFFFFFF` and sets
  `MATHWARNING` and `MATHCARRY`).
- Writing the low byte of any math pair clears its high byte to zero.

## Joypad and `SPRSYS` `LEFTHAND`

Reading `JOYSTICK` (`$FCB0`) returns active-high D-pad directions in bits 7–4 (`Up`, `Down`,
`Left`, `Right`) and `Option 1`, `Option 2`, `B`, `A` in bits 3–0; `SWITCHES` (`$FCB1`) bit 0
returns `Pause`. When `SPRSYS` (`$FC92`) bit 3 (`LEFTHAND`) is set, Suzy swaps `Up`↔`Down`
(bits 7↔6) and `Left`↔`Right` (bits 5↔4) while leaving action and option buttons unchanged.

## Sprite Blitter (SCB Engine)

Writing bit 0 of `SPRGO` (`$FC91`) with `SUZYBUSEN` (`$FC90`) set walks the Sprite Control Block
list from `SCBNEXT` (`$FC10–$FC11`) until `SCBNEXT & $FF00 == 0`. Suzy decodes both literal and
packed/RLE sprite lines (`1–4 bpp`), scales via 8.8 fixed-point `SPRHSIZ`/`SPRVSIZ` with per-line
`STRETCH` and `TILT`, cycles quadrants counter-clockwise (`DR → UR → UL → DL`), supports all 8
sprite types (`BACKGROUND` through `SHADOW`), updates the collision buffer (`COLLBAS`), and writes
the highest collided ID and optional `EVER_ON` flag to `SCBADR + COLLOFF`.
