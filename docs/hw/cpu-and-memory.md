# CPU and memory map

The Atari Lynx uses a **G65SC02** CMOS processor embedded inside Mikey, clocked at **4 MHz**
(one bus cycle every 4 ticks of the 16 MHz master clock), sharing 64 KiB of RAM with Suzy and
Mikey's LCD controller.

## The 65SC02 (`forge-6502`)

`lynxemu` uses emuforge's shared `forge-6502` crate configured with `Variant::Cmos65sc02`,
implemented from the GTE/WDC G65SC02 public data sheets and Bruce Clark's *Decimal Mode*.

Key CMOS differences over an NMOS 6502:

- **New instructions:** `BRA` (unconditional relative branch), `PHX`/`PLX`/`PHY`/`PLY`, `STZ`
  (store zero), `TRB`/`TSB` (test and reset/set bits), `INC A`/`DEC A`, and `WAI`/`STP`.
- **New addressing modes:** `(zp)` zero-page indirect (no index), `JMP (abs,X)`, and `BIT`
  immediate / `zp,X` / `abs,X`.
- **Bug fixes:** `JMP ($xxFF)` crosses page boundaries cleanly (fetching the high byte from
  `$xxFF + 1` instead of `$xx00`, taking 6 cycles); `ADC`/`SBC` in decimal mode (`D = 1`) set
  valid `N`, `Z`, and `V` flags and take 1 extra cycle; interrupts (`IRQ`/`NMI`/`BRK`) clear the
  `D` flag automatically.
- **Unassigned opcodes:** Act as multi-cycle NOPs rather than NMOS illegal operations.

## Memory map and `MAPCTL` (`$FFF9`)

All 64 KiB (`$0000–$FFFF`) are backed by RAM. Addresses `$0000–$FBFF` always access RAM directly.
Above `$FBFF`, the 4 low bits of **`MAPCTL` (`$FFF9`)** independently disable hardware overlays
(bit = `0` maps hardware, bit = `1` exposes underlying RAM):

| Address range | `MAPCTL` bit | Bit = `0` (mapped) | Bit = `1` (unmapped) |
|---|---|---|---|
| `$0000–$00FF` | None | Zero page RAM | Zero page RAM |
| `$0100–$01FF` | None | Hardware stack RAM | Hardware stack RAM |
| `$0200–$FBFF` | None | General RAM (stage-0 boot loads at `$0200`) | General RAM |
| `$FC00–$FCFF` | Bit 0 (`$01`) | Suzy registers ([Suzy](suzy.md)) | RAM |
| `$FD00–$FDFF` | Bit 1 (`$02`) | Mikey registers ([Mikey](mikey.md)) | RAM |
| `$FE00–$FFF7` | Bit 2 (`$04`) | Boot ROM / HLE traps ([Built-in HLE boot loader](boot.md)) | RAM |
| `$FFF8` | None | RAM | RAM |
| `$FFF9` | None | Always `MAPCTL` register (read/write) | Always `MAPCTL` register |
| `$FFFA–$FFFF` | Bit 3 (`$08`) | Boot ROM vectors (`NMI`, `RESET`, `IRQ` → `$FE00`) | RAM vectors (`$FFFA–$FFFF`) |

`MAPCTL` resets to `$00` (all four overlays enabled). Commercial games normally write `$0C` (bits
2 and 3 set) once stage-0/stage-1 loading completes so `$FE00–$FFF7` and the interrupt vectors at
`$FFFA–$FFFF` come from RAM while Suzy (`$FC00`) and Mikey (`$FD00`) remain mapped.

## Example: installing an IRQ handler

1. After stage-0 decryption starts at `$0200`, `MAPCTL` is still `$00`, so `$FFFE–$FFFF` read the
   boot vector (`$FE00`) rather than RAM.
2. The game writes its IRQ handler address to RAM at `$FFFE` and `$FFFF` (writes to `$FFFA–$FFFF`
   always land in RAM).
3. The game writes `$0C` (or `$08`) to `$FFF9` (`MAPCTL`), switching `$FFFA–$FFFF` over to RAM
   while keeping Suzy (`$FC00`) and Mikey (`$FD00`) visible.
4. On the next Mikey timer borrow-out with `INT_ENABLE` set, `mikey.irq()` pulls `/IRQ` low and
   `forge-6502` fetches the vector from RAM `$FFFE–$FFFF`.

## Sources and guesses

- **Sources:** GTE/WDC G65SC02 public data sheets, Bruce Clark's *Decimal Mode*, Epyx / Atari Lynx
  hardware documentation, and `cc65` `asminc/lynx.inc`.
- **Guesses / simplifications:** `$FFF8` is treated as plain RAM (`MAPCTL` bit 7 vector-write
  protection is not enforced); reads of `$FE00–$FFF7` while boot ROM is mapped outside the
  `$FE00`/`$FE4A` HLE traps return `$60` (`RTS`) and increment `rom_access_count`.
