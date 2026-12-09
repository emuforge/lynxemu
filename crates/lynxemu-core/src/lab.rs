//! Title identification and missing-header orientation metadata for front ends and the lab
//! (`guides/spec.md`, "The lab").
//!
//! Uses a pure-Rust SHA-1 digest of the ROM payload (stripping the 64-byte `.lnx` Handy header
//! when present so `.lnx` and `.lyx` dumps of the same cartridge share one title ID).

use crate::cart::Rotation;

/// Known portrait-mode Atari Lynx cartridges whose headerless `.lyx` dumps (or `.lnx` dumps
/// with a zero rotation byte) require physical 90° screen and D-pad rotation.
///
/// Verified visually on each title's live display output. Hardware emulation in `Lynx` never
/// consults this table; front ends and the lab use it only as container metadata when the
/// user selects `Auto` orientation and the file header omits rotation.
const KNOWN_VERTICAL: &[(&str, Rotation)] = &[
    // Centipede (USA) (Proto) — 90° CCW
    ("59a5185203e3550b1cad7b28489915bc8de80851", Rotation::Left),
    // Gauntlet - The Third Encounter (World) — 90° CW
    ("41d27f0717a93d05a9d3d1110f571f791d330f55", Rotation::Right),
    // Klax (World) — 90° CW
    ("a1d2dc0771f4a30e539ab3261a21cc71adc71550", Rotation::Right),
    // NFL Football (USA, Europe) — 90° CCW
    ("caea445bddcf75bcbe13920718279220d1acb869", Rotation::Left),
    // Raiden (USA) (Beta) — 90° CCW
    ("df48f69a7257a40844812e5b0bda9efdf093b7f6", Rotation::Left),
];

/// Returns the lowercase SHA-1 hex digest of an Atari Lynx cartridge's ROM payload.
#[must_use]
pub fn identify(bytes: &[u8]) -> String {
    let payload = if bytes.len() > 64 && &bytes[0..4] == b"LYNX" { &bytes[64..] } else { bytes };
    let digest = sha1(payload);
    let mut hex = String::with_capacity(40);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

/// Looks up the physical screen orientation for a known vertical cartridge by payload SHA-1.
#[must_use]
pub fn known_rotation(bytes: &[u8]) -> Option<Rotation> {
    let id = identify(bytes);
    KNOWN_VERTICAL.iter().find(|(hash, _)| *hash == id).map(|(_, rot)| *rot)
}

/// Returns the effective `Auto` orientation for a cartridge: the `.lnx` header rotation when
/// declared, falling back to [`known_rotation`] for headerless `.lyx` dumps.
#[must_use]
pub fn preferred_rotation(header: Rotation, bytes: &[u8]) -> Rotation {
    if header != Rotation::None { header } else { known_rotation(bytes).unwrap_or(Rotation::None) }
}

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];
    let bit_len = (data.len() as u64) * 8;

    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC_u32),
                _ => (b ^ c ^ d, 0xCA62_C1D6_u32),
            };
            let temp =
                a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }

    let mut out = [0u8; 20];
    for (i, &word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_matches_standard_vector_and_strips_lnx_header() {
        assert_eq!(identify(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        let mut lnx = vec![0u8; 64];
        lnx[0..4].copy_from_slice(b"LYNX");
        lnx.extend_from_slice(b"abc");
        assert_eq!(identify(&lnx), identify(b"abc"));
    }

    #[test]
    fn preferred_rotation_respects_explicit_header_and_falls_back_cleanly() {
        assert_eq!(preferred_rotation(Rotation::Left, b"unknown"), Rotation::Left);
        assert_eq!(preferred_rotation(Rotation::Right, b"unknown"), Rotation::Right);
        assert_eq!(preferred_rotation(Rotation::None, b"unknown"), Rotation::None);
        assert_eq!(known_rotation(b"unknown"), None);
    }
}
