# The hardware

The Atari Lynx pairs two custom ASICs—**Mikey** (65SC02 CPU, timers, audio, LCD, interrupts, GPIO,
UART) and **Suzy** (hardware math, sprite blitter, inputs, cartridge bus)—sharing 64 KiB of RAM.

- [CPU and memory map](cpu-and-memory.md): the 4 MHz CMOS 65SC02 and `MAPCTL` (`$FFF9`)
- [Mikey (timers, audio, LCD, UART)](mikey.md): `$FD00–$FDFF` registers, timer linking, scanout, and audio
- [Suzy (math, sprites, input)](suzy.md): `$FC00–$FCFF` math coprocessor, SCB sprite blitter, and joypad
- [Cartridges and EEPROM](cartridges.md): `.lnx`/`.lyx`/`.o` formats, shift-register addressing, and Microwire EEPROM
- [Built-in HLE boot loader](boot.md): stage-0 `c^3 mod N` decryption and `$FE00`/`$FE4A` boot traps
