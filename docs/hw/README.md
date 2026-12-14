# The hardware

How the Atari Lynx hardware and cartridge formats work, and how lynxemu emulates them in pure Rust.
The Lynx pairs two custom ASICs, **Mikey** (65SC02 CPU, timers, audio, LCD, interrupts, GPIO,
UART) and **Suzy** (hardware math, sprite blitter, inputs, cartridge bus), sharing 64 KiB of RAM.

## Hardware map

```text
                       16 MHz Master Clock
                                |
           +--------------------+--------------------+
           |                                         |
     +-----+------------------------------+    +-----+-------------------------+
     |               Mikey                |    |             Suzy              |
     |  65SC02 CPU (4 MHz)  [MAPCTL $FFF9]|    |  Hardware Math (16x16, 32/16) |
     |  8 Chainable Timers ($FD00..$FD1F) |    |  SCB Sprite Blitter (1-4 bpp) |
     |  4 LFSR Audio Chs + Lynx II Stereo |    |  Joypad ($FCB0), Pause ($FCB1)|
     |  160x102 4bpp LCD + 16-Color Pal   |    |  Cart Ports RCART0/1 ($FCB2-3)|
     |  GPIO ($FD87/$FD8B) + ComLynx UART |    |         [hw/suzy.md]          |
     |           [hw/mikey.md]            |    +---------------+---------------+
     +-----+--------------+---------------+                    |
           |              |                                    |
           |      +-------+--------+                           |
           |      |  64 KiB RAM    |<--------------------------+
           |      | ($0000..$FFFF) |   (VIDBAS / COLLBAS / SCB DMA)
           |      |[cpu-and-memory]|
           |      +----------------+
           |
           +---> Shift Register & Microwire EEPROM ($FD87/$FD8B + $FCB2-3)
           |     [hw/cartridges.md]
           +---> Built-in HLE Stage-0 Boot Loader ($FE00 / $FE4A)
                 [hw/boot.md]
```

## Subsystems

- **[CPU and memory map](cpu-and-memory.md):** 4 MHz CMOS 65SC02 (`forge-6502`) and `MAPCTL`
  (`$FFF9`) overlay switching.
- **[Mikey (timers, audio, LCD, UART)](mikey.md):** `$FD00..$FDFF` registers, timer borrow-out
  chains, LCD scanout and per-line palette, 4-channel LFSR stereo audio, and ComLynx UART.
- **[Suzy (math, sprites, input)](suzy.md):** `$FC00..$FCFF` hardware multiply/divide, SCB sprite
  blitter walkthrough, joypad/switches, and `SPRSYS.LEFTHAND` swapping.
- **[Cartridges and EEPROM](cartridges.md):** `.lnx`/`.lyx`/`.o` formats, shift-register block
  addressing, Microwire `93C46` through `93C86` serial EEPROM, and orientation/SHA-1 identification.
- **[Built-in HLE boot loader](boot.md):** Stage-0 `c^3 mod N` decryption into `$0200` and
  `$FE00`/`$FE4A` boot traps with no external `lynxboot.img`.
