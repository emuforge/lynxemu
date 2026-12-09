//! High-level Atari Lynx boot ROM replacement and stage-0 cartridge decryption.
//!
//! Written from public Atari Lynx cartridge format documentation (`cc65`'s `libsrc/lynx/bootldr.s`
//! by Karri Kaksonen and `42Bastian/new_bll`'s `lynxenc` specification by David Huseby, Zlib
//! license). No bytes or code from Atari's 512-byte boot ROM are included.
//!
//! The Atari Lynx hardware boot ROM initializes Mikey and Suzy, reads the first encrypted
//! stage-0 loader frame from cartridge `BANK0` (a count byte `256 - blocks` followed by `blocks`
//! 51-byte ciphertext blocks), decrypts each block via `m = c^3 mod N` using the publicly
//! documented 51-byte modulus `N`, verifies the `0x15` framing byte, reconstructs the 50-byte
//! plaintext chunks by cumulative addition into RAM at `$0200`, and jumps to `$0200`.

use crate::cart::Cartridge;

/// 51-byte (408-bit) big-endian public modulus from public Atari Lynx cartridge documentation
/// (`42Bastian/new_bll` `lynxenc/keys.h`, Zlib).
const PUBLIC_MODULUS: [u8; 51] = [
    0x35, 0xB5, 0xA3, 0x94, 0x28, 0x06, 0xD8, 0xA2, 0x26, 0x95, 0xD7, 0x71, 0xB2, 0x3C, 0xFD, 0x56,
    0x1C, 0x4A, 0x19, 0xB6, 0xA3, 0xB0, 0x26, 0x00, 0x36, 0x5A, 0x30, 0x6E, 0x3C, 0x4D, 0x63, 0x38,
    0x1B, 0xD4, 0x1C, 0x13, 0x64, 0x89, 0x36, 0x4C, 0xF2, 0xBA, 0x2A, 0x58, 0xF4, 0xFE, 0xE1, 0xFD,
    0xAC, 0x7E, 0x79,
];

/// Expected leading magic byte of each decrypted 51-byte Lynx stage-0 block.
const MAGIC_BYTE: u8 = 0x15;

/// Result of running the HLE cartridge stage-0 boot loader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BootResult {
    /// Entry PC for the 65SC02 CPU (normally `$0200`, or `load_addr` for BLL `.o` files).
    pub entry_pc: u16,
    /// Number of decrypted stage-0 bytes written to RAM.
    pub loaded_bytes: usize,
    /// Whether the stage-0 frame passed `0x15` framing validation.
    pub verified: bool,
}

/// Decrypts the stage-0 cartridge loader from `cart` into `ram` starting at `$0200`.
///
/// Advances `cart`'s `BANK0` counter past the encrypted frame so the cartridge's stage-0
/// loader can immediately read its secondary loader via `RCART0`, matching hardware behavior.
pub fn boot_cartridge(cart: &mut Cartridge, ram: &mut [u8; 0x10000]) -> BootResult {
    if let Some(hb) = &cart.homebrew {
        let start = usize::from(hb.load_addr);
        let len = hb.data.len().min(0x10000 - start);
        ram[start..start + len].copy_from_slice(&hb.data[..len]);
        return BootResult { entry_pc: hb.load_addr, loaded_bytes: len, verified: true };
    }

    cart.reset();
    // Atari Lynx hardware boot leaves the stage-0 destination pointer at ZP ($05:$06) = $0200.
    // Commercial stage-0 loaders update ($05:$06) (e.g. `STZ $05; INC $06` -> $0300) and jump
    // to `$FE4A` to decrypt and execute Frame 2.
    ram[0x05] = 0x00;
    ram[0x06] = 0x02;
    let Some((f1_bytes, f1_ok)) = decrypt_frame(cart, ram, 0x0200) else {
        return BootResult { entry_pc: 0x0200, loaded_bytes: 0, verified: false };
    };

    BootResult { entry_pc: 0x0200, loaded_bytes: f1_bytes, verified: f1_ok }
}

/// Handles a jump into `$FE4A` while the boot ROM is mapped: decrypts the next encrypted
/// cartridge frame from `BANK0` into the destination address in ZP `($05:$06)` and jumps
/// back to `$0200` (where stage-0 loaders self-modify the opening `BRA` to dispatch to
/// their stage-1 code and call the newly decrypted frame at `$0300`).
pub fn trap_fe4a(cart: &mut Cartridge, ram: &mut [u8; 0x10000]) -> Option<u16> {
    let dest = u16::from_le_bytes([ram[0x05], ram[0x06]]);
    decrypt_frame(cart, ram, usize::from(dest))?;
    Some(0x0200)
}

/// Reads and decrypts one encrypted Lynx boot frame (`count_byte` + `blocks * 51` bytes) into
/// `ram` starting at `dest_start`. Returns `Some((bytes_written, all_magic_ok))` if `count_byte`
/// specifies `1..=5` blocks.
pub fn decrypt_frame(
    cart: &mut Cartridge,
    ram: &mut [u8; 0x10000],
    dest_start: usize,
) -> Option<(usize, bool)> {
    let count_byte = cart.read_bank0();
    let blocks = usize::from(0u8.wrapping_sub(count_byte));
    if blocks == 0 || blocks > 5 {
        return None;
    }

    let mut dest = dest_start;
    let mut acc: u8 = 0;
    let mut verified = true;

    for _ in 0..blocks {
        let mut ct_rev = [0u8; 51];
        for slot in ct_rev.iter_mut().rev() {
            *slot = cart.read_bank0();
        }
        let plain_block = mod_cube(&ct_rev, &PUBLIC_MODULUS);
        if plain_block[0] != MAGIC_BYTE {
            verified = false;
        }
        for &delta in plain_block[1..].iter().rev() {
            acc = acc.wrapping_add(delta);
            if dest < 0x10000 {
                ram[dest] = acc;
                dest += 1;
            }
        }
    }

    Some((dest - dest_start, verified))
}

/// Computes `c^3 mod m` for 51-byte big-endian unsigned integers (`0 <= c`).
fn mod_cube(c: &[u8; 51], m: &[u8; 51]) -> [u8; 51] {
    let c_mod = mod_reduce_51(c, m);
    let c2 = mod_mul(&c_mod, &c_mod, m);
    mod_mul(&c2, &c_mod, m)
}

/// Computes `(a * b) mod m` for 51-byte big-endian unsigned integers using binary shift-and-add.
fn mod_mul(a: &[u8; 51], b: &[u8; 51], m: &[u8; 51]) -> [u8; 51] {
    let mut res = [0u8; 51];
    for &byte in b {
        for bit in (0..8).rev() {
            // res = (res * 2) mod m
            let carry = shl1(&mut res);
            if carry || ge(&res, m) {
                sub_in_place(&mut res, m);
            }
            if (byte >> bit) & 1 != 0 {
                // res = (res + a) mod m
                let carry = add_in_place(&mut res, a);
                if carry || ge(&res, m) {
                    sub_in_place(&mut res, m);
                }
            }
        }
    }
    res
}

fn mod_reduce_51(x: &[u8; 51], m: &[u8; 51]) -> [u8; 51] {
    let mut out = *x;
    while ge(&out, m) {
        sub_in_place(&mut out, m);
    }
    out
}

fn shl1(a: &mut [u8; 51]) -> bool {
    let mut carry = 0u8;
    for byte in a.iter_mut().rev() {
        let next_carry = *byte >> 7;
        *byte = (*byte << 1) | carry;
        carry = next_carry;
    }
    carry != 0
}

fn add_in_place(a: &mut [u8; 51], b: &[u8; 51]) -> bool {
    let mut carry = 0u16;
    for i in (0..51).rev() {
        let sum = u16::from(a[i]) + u16::from(b[i]) + carry;
        a[i] = sum as u8;
        carry = sum >> 8;
    }
    carry != 0
}

fn sub_in_place(a: &mut [u8; 51], b: &[u8; 51]) {
    let mut borrow = 0i16;
    for i in (0..51).rev() {
        let diff = i16::from(a[i]) - i16::from(b[i]) - borrow;
        if diff < 0 {
            a[i] = (diff + 256) as u8;
            borrow = 1;
        } else {
            a[i] = diff as u8;
            borrow = 0;
        }
    }
}

fn ge(a: &[u8; 51], b: &[u8; 51]) -> bool {
    for i in 0..51 {
        if a[i] != b[i] {
            return a[i] > b[i];
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verified against the public `cc65` `libsrc/lynx/bootldr.s` bootloader vector.
    #[test]
    fn decrypts_cc65_bootloader_vector_exactly() {
        let mut rom = vec![0u8; 512];
        // Byte 0: 0xFF = 256 - 1 block; bytes 1..52: encrypted cc65 bootloader.
        let encrypted: [u8; 52] = [
            0xFF, 0xB6, 0xBB, 0x82, 0xD5, 0x9F, 0x48, 0xCF, 0x23, 0x37, 0x8E, 0x07, 0x38, 0xF5,
            0xB6, 0x30, 0xD6, 0x2F, 0x12, 0x29, 0x9F, 0x43, 0x5B, 0x2E, 0xF5, 0x66, 0x5C, 0xDB,
            0x93, 0x1A, 0x78, 0x55, 0x5E, 0xC9, 0x0D, 0x72, 0x1B, 0xE9, 0xD8, 0x4D, 0x2F, 0xE4,
            0x95, 0xC0, 0x4F, 0x7F, 0x1B, 0x66, 0x8B, 0xA7, 0xFC, 0x21,
        ];
        rom[..52].copy_from_slice(&encrypted);
        rom[52] = 0xA2; // Next byte in cart should be read by stage-0 loader

        let mut cart = Cartridge::load(&rom).expect("valid lyx");
        let mut ram = [0u8; 0x10000];
        let res = boot_cartridge(&mut cart, &mut ram);
        assert!(res.verified);
        assert_eq!(res.entry_pc, 0x0200);
        assert_eq!(res.loaded_bytes, 50);

        let expected: [u8; 50] = [
            0x9C, 0xF9, 0xFF, 0xA0, 0x1F, 0xA9, 0x00, 0x99, 0xA0, 0xFD, 0x88, 0x10, 0xFA, 0xA9,
            0x04, 0x8D, 0x8C, 0xFD, 0xA9, 0x1A, 0x8D, 0x8A, 0xFD, 0xA9, 0x0B, 0x85, 0x1A, 0x8D,
            0x8B, 0xFD, 0xA2, 0x00, 0xA0, 0x97, 0xAD, 0xB2, 0xFC, 0x9D, 0x68, 0xFB, 0xE8, 0x88,
            0xD0, 0xF6, 0x4C, 0x68, 0xFB, 0x00, 0x00, 0x00,
        ];
        assert_eq!(&ram[0x0200..0x0232], &expected);
        assert_eq!(cart.read_bank0(), 0xA2);
    }
}
