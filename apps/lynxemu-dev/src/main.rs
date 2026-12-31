//! Developer tool for `lynxemu`: runs games headless, checks determinism and savestate reloads,
//! times the core, and dumps screenshots (`shot`) for visual inspection.
#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use forge_app::files;
use lynxemu_core::input::joy;
use lynxemu_core::{Input, Lynx};

const EXTENSIONS: &[&str] = &["lnx", "lyx", "o"];

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn write_ppm(path: &Path, width: usize, height: usize, rgb: &[u8]) -> Result<(), String> {
    let mut out = format!("P6\n{width} {height}\n255\n").into_bytes();
    out.extend_from_slice(rgb);
    fs::write(path, out).map_err(|e| format!("write {}: {e}", path.display()))
}

fn write_wav(path: &Path, sample_rate: u32, samples: &[i16]) -> Result<(), String> {
    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36 + data_bytes;
    let byte_rate = sample_rate * 4;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&2u16.to_le_bytes()); // stereo
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    fs::write(path, out).map_err(|e| format!("write {}: {e}", path.display()))
}

fn non_black_pixels(rgba: &[u8]) -> usize {
    rgba.as_chunks::<4>().0.iter().filter(|p| p[0] != 0 || p[1] != 0 || p[2] != 0).count()
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let usage = "usage: lynxemu-dev <run|verify|core|reload|shot|wav|diag|trace|dump|audio-scan|inspect> <rom> [frames] [out]";
    if matches!(args.first().map(String::as_str), Some("-h" | "--help" | "help")) {
        println!("{usage}");
        return ExitCode::SUCCESS;
    }
    if args.len() < 2 {
        eprintln!("{usage}");
        return ExitCode::from(2);
    }

    let cmd = args[0].as_str();
    let rom_path = Path::new(&args[1]);
    let frames: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(180);

    let data = match files::read_game(rom_path, EXTENSIONS) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("error reading {}: {e}", rom_path.display());
            return ExitCode::FAILURE;
        }
    };

    match cmd {
        "run" | "core" => {
            let mut lynx = match Lynx::load(&data) {
                Ok(l) => l,
                Err(e) => {
                    eprintln!("load error: {e}");
                    return ExitCode::FAILURE;
                }
            };
            let t0 = Instant::now();
            let mut pic_hash = 0u64;
            let mut snd_hash = 0u64;
            for f in 0..frames {
                let input = if f == 90 || f == 91 || f == 150 || f == 151 {
                    Input { joystick: joy::A, switches: 0 }
                } else {
                    Input::default()
                };
                lynx.run_frame(input);
                pic_hash ^= fnv1a(lynx.picture_rgba()).rotate_left((f % 63) as u32);
                let audio_bytes: Vec<u8> =
                    lynx.audio().iter().flat_map(|s| s.to_le_bytes()).collect();
                snd_hash ^= fnv1a(&audio_bytes).rotate_left((f % 63) as u32);
            }
            let elapsed = t0.elapsed();
            let us = elapsed.as_secs_f64() * 1e6 / frames.max(1) as f64;
            let lit = non_black_pixels(lynx.picture_rgba());
            println!(
                "ok boot={} loaded={} pc={:04X} frames={} lit={} scbs={} rom_reads={} us={:.1} pic={:016x} snd={:016x} ram={:016x}",
                lynx.boot_result.verified,
                lynx.boot_result.loaded_bytes,
                lynx.cpu.pc,
                frames,
                lit,
                lynx.suzy.scbs_drawn,
                lynx.rom_access_count,
                us,
                pic_hash,
                snd_hash,
                fnv1a(&lynx.ram),
            );
            ExitCode::SUCCESS
        }
        "verify" => {
            let mut a = Lynx::load(&data).expect("load a");
            let mut b = Lynx::load(&data).expect("load b");
            for f in 0..frames {
                let input = if f % 60 == 30 {
                    Input { joystick: joy::A, switches: 0 }
                } else {
                    Input::default()
                };
                a.run_frame(input);
                b.run_frame(input);
                if a.ram != b.ram || a.picture_rgba() != b.picture_rgba() || a.audio() != b.audio()
                {
                    eprintln!("non-deterministic at frame {f}");
                    return ExitCode::FAILURE;
                }
            }
            println!("verify ok: {frames} frames identical");
            ExitCode::SUCCESS
        }
        "reload" => {
            let mut a = Lynx::load(&data).expect("load a");
            let mut b = Lynx::load(&data).expect("load b");
            let half = frames / 2;
            for _ in 0..half {
                a.run_frame(Input::default());
            }
            let state = a.save_state();
            if let Err(e) = b.load_state(&state) {
                eprintln!("reload failed: {e}");
                return ExitCode::FAILURE;
            }
            for f in half..frames {
                a.run_frame(Input::default());
                b.run_frame(Input::default());
                if a.ram != b.ram || a.picture_rgba() != b.picture_rgba() || a.audio() != b.audio()
                {
                    eprintln!("reload mismatch at frame {f}");
                    return ExitCode::FAILURE;
                }
            }
            println!("reload ok: {frames} frames matched after reload at frame {half}");
            ExitCode::SUCCESS
        }
        "trace" => {
            let win_start: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(usize::MAX);
            let win_end: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
            let mut lynx = Lynx::load(&data).expect("load");
            println!(
                "boot: verified={} loaded={} entry={:04X} cart_pos={:?} page0={}",
                lynx.boot_result.verified,
                lynx.boot_result.loaded_bytes,
                lynx.boot_result.entry_pc,
                lynx.cart.position(),
                lynx.cart.page_size0(),
            );
            let mut last_map = lynx.mikey.mapctl;
            let mut fe00_calls = 0usize;
            for i in 0..200_000usize {
                let pc = lynx.cpu.pc;
                if i >= win_start && i <= win_end {
                    println!(
                        "#{i:06} PC={:04X} op={:02X} A={:02X} X={:02X} Y={:02X} S={:02X} P={:02X} cart={:?}",
                        pc,
                        lynx.ram[usize::from(pc)],
                        lynx.cpu.a,
                        lynx.cpu.x,
                        lynx.cpu.y,
                        lynx.cpu.s,
                        lynx.cpu.p,
                        lynx.cart.position(),
                    );
                }
                if pc == 0xFE00 || pc == 0xFE4A {
                    fe00_calls += 1;
                    if fe00_calls <= 20 {
                        let s = lynx.cpu.s;
                        let ret_lo = lynx.ram[0x0100 + usize::from(s.wrapping_add(1))];
                        let ret_hi = lynx.ram[0x0100 + usize::from(s.wrapping_add(2))];
                        let ret_pc = u16::from_le_bytes([ret_lo, ret_hi]);
                        println!(
                            "#{i:06} CALL {:04X} ret~{:04X} A={:02X} X={:02X} Y={:02X} S={:02X} P={:02X} cart={:?} ZP05={:02X}{:02X}",
                            pc,
                            ret_pc,
                            lynx.cpu.a,
                            lynx.cpu.x,
                            lynx.cpu.y,
                            lynx.cpu.s,
                            lynx.cpu.p,
                            lynx.cart.position(),
                            lynx.ram[0x06],
                            lynx.ram[0x05],
                        );
                    }
                }
                lynx.step_one();
                if lynx.mikey.mapctl != last_map {
                    println!(
                        "#{i:06} MAPCTL {:02X} -> {:02X} at PC={:04X} cart={:?}",
                        last_map,
                        lynx.mikey.mapctl,
                        lynx.cpu.pc,
                        lynx.cart.position(),
                    );
                    last_map = lynx.mikey.mapctl;
                }
            }
            println!(
                "end: PC={:04X} fe00_calls={} rom_reads={} scbs={} cart={:?} dispadr={:04X} dispctl={:02X} MAP={:02X}",
                lynx.cpu.pc,
                fe00_calls,
                lynx.rom_access_count,
                lynx.suzy.scbs_drawn,
                lynx.cart.position(),
                lynx.mikey.dispadr,
                lynx.mikey.dispctl,
                lynx.mikey.mapctl,
            );
            ExitCode::SUCCESS
        }
        "diag" => {
            let mut lynx = Lynx::load(&data).expect("load");
            for f in 0..frames {
                let input = if f == 90 || f == 91 || f == 150 || f == 151 {
                    Input { joystick: joy::A, switches: 0 }
                } else {
                    Input::default()
                };
                lynx.run_frame(input);
            }
            println!(
                "PC={:04X} A={:02X} X={:02X} Y={:02X} S={:02X} P={:02X} sleep={} MAP={:02X} IRQ={:02X}",
                lynx.cpu.pc,
                lynx.cpu.a,
                lynx.cpu.x,
                lynx.cpu.y,
                lynx.cpu.s,
                lynx.cpu.p,
                lynx.mikey.cpu_sleep,
                lynx.mikey.mapctl,
                lynx.mikey.irq_pending,
            );
            println!(
                "DISP: ctl={:02X} adr={:04X} serctl={:02X} frames={}",
                lynx.mikey.dispctl, lynx.mikey.dispadr, lynx.mikey.serctl, lynx.mikey.frame_count,
            );
            for (i, t) in lynx.mikey.timers.iter().enumerate() {
                if t.control_a != 0 || t.backup != 0 || t.control_b != 0 {
                    println!(
                        "  T{i}: bk={:02X} ca={:02X} cnt={:02X} cb={:02X}",
                        t.backup, t.control_a, t.count, t.control_b
                    );
                }
            }
            println!(
                "SUZY: busen={:02X} sprgo={:02X} sprsys={:02X} scbnext={:04X} vidbas={:04X} scbs={} rom_reads={} cart={:?}",
                lynx.suzy.suzybusen,
                lynx.suzy.sprgo,
                lynx.suzy.sprsys_write,
                lynx.suzy.scbnext,
                lynx.suzy.vidbas,
                lynx.suzy.scbs_drawn,
                lynx.rom_access_count,
                lynx.cart.position(),
            );
            let nonzero_pal: Vec<(usize, [u8; 4])> = lynx
                .mikey
                .pal_rgba
                .iter()
                .enumerate()
                .filter(|(_, p)| p[0] != 0 || p[1] != 0 || p[2] != 0)
                .map(|(i, &p)| (i, p))
                .collect();
            println!("PAL nonzero: {nonzero_pal:?}");
            ExitCode::SUCCESS
        }
        "shot" => {
            let out_path = Path::new(args.get(3).map_or("shot.ppm", String::as_str));
            let hold_joy: u8 =
                args.get(4).and_then(|s| u8::from_str_radix(s, 16).ok()).unwrap_or(0);
            let hold_sw: u8 = args.get(5).and_then(|s| u8::from_str_radix(s, 16).ok()).unwrap_or(0);
            let mut lynx = Lynx::load(&data).expect("load");
            let rot = lynxemu_core::lab::preferred_rotation(lynx.rotation(), &data);
            for f in 0..frames {
                let input = if (hold_joy != 0 || hold_sw != 0) && f + 30 >= frames {
                    Input { joystick: hold_joy, switches: hold_sw }.rotated(rot)
                } else {
                    let press_a = matches!(
                        f,
                        90..=92 | 150..=152 | 420..=424 | 500..=504 | 580..=584 | 660..=664
                    );
                    if press_a { Input { joystick: joy::A, switches: 0 } } else { Input::default() }
                };
                lynx.run_frame(input);
            }
            let (w, h, rgb) = lynx.picture_rgb(rot);
            if let Err(e) = write_ppm(out_path, w, h, &rgb) {
                eprintln!("{e}");
                return ExitCode::FAILURE;
            }
            let lit = non_black_pixels(lynx.picture_rgba());
            println!(
                "shot {} ({w}x{h}) boot={} lit={} scbs={} rom_reads={} pc={:04X}",
                out_path.display(),
                lynx.boot_result.verified,
                lit,
                lynx.suzy.scbs_drawn,
                lynx.rom_access_count,
                lynx.cpu.pc,
            );
            ExitCode::SUCCESS
        }
        "wav" => {
            let out_path = Path::new(args.get(3).map_or("out.wav", String::as_str));
            let mut lynx = Lynx::load(&data).expect("load");
            let mut pcm = Vec::with_capacity(frames * 1600);
            for f in 0..frames {
                let press_a = matches!(f, 90..=92 | 150..=152);
                let input = if press_a {
                    Input { joystick: joy::A, switches: 0 }
                } else {
                    Input::default()
                };
                lynx.run_frame(input);
                pcm.extend_from_slice(lynx.audio());
            }
            if let Err(e) = write_wav(out_path, lynx.sound_rate() as u32, &pcm) {
                eprintln!("{e}");
                return ExitCode::FAILURE;
            }
            let n = (pcm.len() / 2).max(1) as f64;
            let mut sum_l = 0.0f64;
            let mut sum_r = 0.0f64;
            let mut sq_l = 0.0f64;
            let mut sq_r = 0.0f64;
            let mut peak = 0i32;
            for pair in pcm.as_chunks::<2>().0 {
                let l = f64::from(pair[0]);
                let r = f64::from(pair[1]);
                sum_l += l;
                sum_r += r;
                sq_l += l * l;
                sq_r += r * r;
                peak = peak.max(i32::from(pair[0]).abs()).max(i32::from(pair[1]).abs());
            }
            println!(
                "wav {} samples={} dc=({:.1},{:.1}) rms=({:.1},{:.1}) peak={peak}",
                out_path.display(),
                pcm.len() / 2,
                sum_l / n,
                sum_r / n,
                (sq_l / n).sqrt(),
                (sq_r / n).sqrt(),
            );
            ExitCode::SUCCESS
        }
        "dump" => {
            let addr = args.get(3).and_then(|s| usize::from_str_radix(s, 16).ok()).unwrap_or(0);
            let len = args.get(4).and_then(|s| usize::from_str_radix(s, 16).ok()).unwrap_or(0x80);
            let mut lynx = Lynx::load(&data).expect("load");
            for f in 0..frames {
                let press_a = matches!(f, 90..=92 | 150..=152 | 240..=242 | 320..=322);
                let input = if press_a {
                    Input { joystick: joy::A, switches: 0 }
                } else {
                    Input::default()
                };
                lynx.run_frame(input);
            }
            for row in (0..len).step_by(16) {
                let a = (addr + row) & 0xFFFF;
                let end = (row + 16).min(len);
                let hex: Vec<String> =
                    (row..end).map(|i| format!("{:02X}", lynx.ram[(addr + i) & 0xFFFF])).collect();
                println!("{a:04X}: {}", hex.join(" "));
            }
            ExitCode::SUCCESS
        }
        "audio-scan" => {
            let mut lynx = Lynx::load(&data).expect("load");
            let mut peak_l = 0i32;
            let mut peak_r = 0i32;
            let mut nonzero_frames = 0usize;
            for f in 0..frames {
                let press_a = matches!(
                    f,
                    90..=92
                        | 150..=152
                        | 240..=242
                        | 320..=322
                        | 420..=422
                        | 500..=502
                        | 600..=602
                );
                let input = if press_a {
                    Input { joystick: joy::A, switches: 0 }
                } else {
                    Input::default()
                };
                lynx.run_frame(input);
                let mut frame_nz = false;
                for pair in lynx.audio().as_chunks::<2>().0 {
                    let l = i32::from(pair[0]).abs();
                    let r = i32::from(pair[1]).abs();
                    peak_l = peak_l.max(l);
                    peak_r = peak_r.max(r);
                    if l != 0 || r != 0 {
                        frame_nz = true;
                    }
                }
                if frame_nz {
                    nonzero_frames += 1;
                }
            }
            let mut aud_refs = 0usize;
            for a in 0x0200usize..0xFBFC {
                if lynx.ram[a + 2] == 0xFD && (0x20..=0x50).contains(&lynx.ram[a + 1]) {
                    aud_refs += 1;
                }
            }
            let lit = non_black_pixels(lynx.picture_rgba());
            println!(
                "lit={lit:5} peak=({peak_l:5},{peak_r:5}) nz={nonzero_frames:3}/{frames} aud_refs={aud_refs:3} sprsys={:02X} dispctl={:02X} mpan={:02X} mstereo={:02X} fmt={:?} rot={:?}",
                lynx.suzy.sprsys_write,
                lynx.mikey.dispctl,
                lynx.mikey.mpan,
                lynx.mikey.mstereo,
                lynx.cart.format,
                lynx.rotation(),
            );
            ExitCode::SUCCESS
        }
        "inspect" => {
            let mut lynx = Lynx::load(&data).expect("load");
            let mut peak_l = 0i32;
            let mut peak_r = 0i32;
            let mut nonzero_frames = 0usize;
            for f in 0..frames {
                let press_a = matches!(f, 90..=92 | 150..=152 | 240..=242 | 320..=322);
                let input = if press_a {
                    Input { joystick: joy::A, switches: 0 }
                } else {
                    Input::default()
                };
                lynx.run_frame(input);
                let mut frame_nz = false;
                for pair in lynx.audio().as_chunks::<2>().0 {
                    let l = i32::from(pair[0]).abs();
                    let r = i32::from(pair[1]).abs();
                    if l > peak_l {
                        peak_l = l;
                    }
                    if r > peak_r {
                        peak_r = r;
                    }
                    if l != 0 || r != 0 {
                        frame_nz = true;
                    }
                }
                if frame_nz {
                    nonzero_frames += 1;
                }
            }
            println!(
                "AUDIO peak=({peak_l},{peak_r}) nz_frames={nonzero_frames}/{frames} mpan={:02X} mstereo={:02X} atten={:02X?}",
                lynx.mikey.mpan, lynx.mikey.mstereo, lynx.mikey.atten,
            );
            for (i, ch) in lynx.mikey.audio.iter().enumerate() {
                println!(
                    "  AUD{i}: vol={:4} feed={:02X} out={:4} shift={:03X} bk={:02X} ca={:02X} cnt={:02X} cb={:02X}",
                    ch.volume,
                    ch.feedback,
                    ch.output,
                    ch.shift,
                    ch.backup,
                    ch.control_a,
                    ch.count,
                    ch.control_b,
                );
            }
            for (i, t) in lynx.mikey.timers.iter().enumerate() {
                if t.control_a != 0 || t.backup != 0 || t.control_b != 0 {
                    println!(
                        "  T{i}: bk={:02X} ca={:02X} cnt={:02X} cb={:02X}",
                        t.backup, t.control_a, t.count, t.control_b
                    );
                }
            }
            println!(
                "SUZY: sprsys={:02X} dispctl={:02X} mapctl={:02X} rot={:?} fmt={:?} title={:?}",
                lynx.suzy.sprsys_write,
                lynx.mikey.dispctl,
                lynx.mikey.mapctl,
                lynx.rotation(),
                lynx.cart.format,
                lynx.title(),
            );
            // Find references to $FCB0 (B0 FC) and $FC92 (92 FC) in RAM.
            for (label, lo, hi) in [("$FCB0", 0xB0u8, 0xFCu8), ("$FC92", 0x92u8, 0xFCu8)] {
                let mut hits = Vec::new();
                for addr in 0x0200usize..0xFBFC {
                    if lynx.ram[addr + 1] == lo && lynx.ram[addr + 2] == hi {
                        let start = addr.saturating_sub(4);
                        let end = (addr + 18).min(0xFC00);
                        let hex: Vec<String> =
                            lynx.ram[start..end].iter().map(|b| format!("{b:02X}")).collect();
                        hits.push(format!("  @{addr:04X} (-4..+18): {}", hex.join(" ")));
                        if hits.len() >= 8 {
                            break;
                        }
                    }
                }
                println!("REFS {label} ({}):", hits.len());
                for h in hits {
                    println!("{h}");
                }
            }
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("unknown subcommand: {cmd}");
            ExitCode::from(2)
        }
    }
}
