//! lynxemu as a libretro and emuforge core: exports both the libretro API and the zero-overhead
//! `emuforge_*` C ABI with embedded Atari Lynx controller assets and ROM identification.

use std::path::Path;

use forge_c::forge_app::files;

fn clean(bytes: &[u8]) -> Option<String> {
    let text: String = bytes
        .iter()
        .take_while(|&&b| b != 0)
        .map(|&b| if (0x20..0x7f).contains(&b) { char::from(b) } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (!text.is_empty()).then_some(text)
}

fn identify(path: &Path) -> Result<forge_c::Identity, String> {
    let bytes = files::read_game(path, lynxemu::EMULATOR.files)?;
    let (header_skip, payload, label) = if bytes.len() > 64 && bytes.starts_with(b"LYNX") {
        (64, &bytes[64..], bytes.get(10..42).and_then(clean))
    } else {
        (0, bytes.as_slice(), None)
    };
    let id = files::game_id(payload);
    Ok(forge_c::Identity { id, label, serial: None, region: None, version: None, header_skip })
}

const ASSETS: forge_c::Assets = forge_c::Assets {
    system_id: "lynx",
    system_name: "Atari Lynx",
    controller_svg: Some(include_str!("../../../assets/controller/lynxemu-controller.svg")),
    controller_layout: Some(include_str!("../../../assets/controller/lynxemu-layout.toml")),
    icon_png: Some(include_bytes!("../../../packaging/linux/lynxemu.png")),
    license: "MPL-2.0",
    repository: "emuforge/lynxemu",
    identify: Some(identify),
};

forge_libretro::export!(lynxemu::CORE);
forge_c::export!(lynxemu::CORE, ASSETS);
