# Roadmap

1. **Core hardware completeness:** 65SC02 (`forge-6502`), Mikey (timers, 4-channel LFSR stereo audio,
   160×102 4bpp LCD scanout with raster palette updates and `DISP_FLIP`), Suzy (hardware multiply/divide,
   full SCB sprite blitter with literal/packed sprites, scaling, stretching, tilting, 4 quadrants, and
   collision depository), cartridge loader (`.lnx`, `.lyx`, `.o`, `AUDIN` bankswitching), Microwire
   EEPROM, and HLE stage-0 cartridge boot.
2. **Commercial library verification:** Test against a broad library of commercial `.lnx`/`.lyx` games,
   verify screen output, controls, audio, rotation, and savestate reload determinism, and fix hardware
   quirks discovered along the way.
3. **Timing & hardware accuracy:** Refine Suzy cycle accounting, Mikey wait-state timing, EEPROM
   wiring variants, and verify CPU cycles against MIT `SingleStepTests/65x02` (`wdc65c02`).
4. **Performance & replay standard:** Add automatic benchmark targets and TAS movie sync checks to
   keep all ten commandments covered.
