//! lynxemu's standalone mode. The app is forge's: this describes the Atari Lynx
//! and joins its core to it.
#![deny(unsafe_code)]

use forge_app::screen::Screen;
use forge_app::standalone::{
    Button, Console, Core, Emulator, Input, Opens, PLAYERS, Setting, Start, Values,
};
#[cfg(feature = "lcd")]
use forge_extra_lcd::{
    BlendMode, ColorProfile, FrameBlender, LYNX_GHOSTING_CHOICES, LcdColorCorrector,
};
use lynxemu_core::input::{joy, switch};
use lynxemu_core::{Input as Held, Lynx, Rotation, SCREEN_HEIGHT, SCREEN_WIDTH};

const fn button(name: &'static str, pad: &'static str) -> Button {
    Button { name, pad }
}

/// Standard Atari Lynx controls: D-pad, A (outer), B (inner), Option 1, Option 2, Pause.
static BUTTONS: [Button; 9] = [
    button("up", "up"),
    button("down", "down"),
    button("left", "left"),
    button("right", "right"),
    button("a", "east"),
    button("b", "south"),
    button("option 1", "l1"),
    button("option 2", "r1"),
    button("pause", "start"),
];

const JOY_BITS: [u8; 8] =
    [joy::UP, joy::DOWN, joy::LEFT, joy::RIGHT, joy::A, joy::B, joy::OPT1, joy::OPT2];

const fn setting(name: &'static str, label: &'static str, values: Values, default: i32) -> Setting {
    Setting {
        name,
        label,
        values,
        default,
        at_reset: false,
        on_controls: false,
        excludes: "",
        per_game: false,
    }
}

/// Flat player-first settings list (most-used at the top, refresh override at the bottom).
const SETTINGS: &[Setting] = &[
    setting(
        "rotation",
        "Screen Rotation",
        Values::Choice(&[
            "Auto",
            "Landscape",
            "Left (90° CCW)",
            "Right (90° CW)",
            "180° (Flipped)",
        ]),
        0,
    ),
    setting("rotate_input", "Auto-Rotate D-Pad", Values::Toggle, 1),
    #[cfg(feature = "lcd")]
    setting(
        "color_correction",
        "LCD Color Correction",
        Values::Choice(ColorProfile::LYNX_CHOICES),
        0,
    ),
    #[cfg(feature = "lcd")]
    setting("lcd_ghosting", "LCD Ghosting", Values::Choice(LYNX_GHOSTING_CHOICES), 0),
    setting(
        "audio_mode",
        "Audio Output",
        Values::Choice(&["Stereo (Lynx II)", "Mono (Lynx I)"]),
        0,
    ),
    setting("audio_lowpass", "Audio Low-Pass Filter", Values::Toggle, 0),
    #[cfg(feature = "refresh")]
    setting(
        "force_60hz",
        "Refresh Rate Override",
        Values::Choice(&["Native", "60 Hz", "75 Hz"]),
        0,
    ),
];

fn setting_value(values: &[i32], name: &str) -> i32 {
    SETTINGS
        .iter()
        .position(|s| s.name == name)
        .and_then(|idx| values.get(idx).copied())
        .unwrap_or_else(|| SETTINGS.iter().find(|s| s.name == name).map_or(0, |s| s.default))
}

fn process_audio(src: &[i16], dst: &mut Vec<i16>, mono: bool, lowpass: bool, prev: &mut [i32; 2]) {
    dst.clear();
    dst.extend_from_slice(src);
    if mono {
        for pair in dst.as_chunks_mut::<2>().0 {
            let m = ((i32::from(pair[0]) + i32::from(pair[1])) >> 1) as i16;
            pair[0] = m;
            pair[1] = m;
        }
    }
    if lowpass {
        for pair in dst.as_chunks_mut::<2>().0 {
            let l = i32::from(pair[0]);
            let r = i32::from(pair[1]);
            prev[0] += ((l - prev[0]) * 3) >> 3;
            prev[1] += ((r - prev[1]) * 3) >> 3;
            pair[0] = prev[0].clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
            pair[1] = prev[1].clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
        }
    }
}

/// What forge-app runs.
pub static EMULATOR: Emulator = Emulator {
    name: "lynxemu",
    version: env!("CARGO_PKG_VERSION"),
    commit: option_env!("EMUFORGE_BUILD_COMMIT"),
    files: &["lnx", "lyx", "o"],
    buttons: &BUTTONS,
    own_screen: true,
    settings: SETTINGS,
    help: "\
D-pad or left stick: directions
East / South: A (outer) and B (inner)
L1 / R1 / Start: Option 1, Option 2 and Pause",
    load: |game, start| Ok(Box::new(Game::load(game, start)?)),
};

struct Game {
    console: Lynx,
    data: Vec<u8>,
    default_rotation: Rotation,
    rotation_setting: i32,
    rotate_input: bool,
    audio_mono: bool,
    audio_lowpass: bool,
    lowpass_prev: [i32; 2],
    sound: Vec<i16>,
    #[cfg(feature = "lcd")]
    color_corrector: LcdColorCorrector,
    #[cfg(feature = "lcd")]
    ghosting_mode: BlendMode,
    #[cfg(feature = "lcd")]
    blender: FrameBlender,
    #[cfg(feature = "refresh")]
    force_60hz: i32,
}

impl Game {
    fn load(game: &[u8], start: &Start) -> Result<Self, String> {
        let mut console = Lynx::load(game).map_err(|e| e.to_string())?;
        if let Some(saved) = start.battery(game)? {
            console.load_save(&saved);
        }
        let default_rotation = lynxemu_core::lab::preferred_rotation(console.rotation(), game);
        let values = start.settings();
        Ok(Self {
            console,
            data: game.to_vec(),
            default_rotation,
            rotation_setting: setting_value(values, "rotation"),
            rotate_input: setting_value(values, "rotate_input") != 0,
            audio_mono: setting_value(values, "audio_mode") == 1,
            audio_lowpass: setting_value(values, "audio_lowpass") != 0,
            lowpass_prev: [0; 2],
            sound: Vec::new(),
            #[cfg(feature = "lcd")]
            color_corrector: LcdColorCorrector::with_settings(
                ColorProfile::from_lynx_index(
                    setting_value(values, "color_correction").max(0) as usize
                ),
                0,
            ),
            #[cfg(feature = "lcd")]
            ghosting_mode: BlendMode::from_lynx_index(
                setting_value(values, "lcd_ghosting").max(0) as usize
            ),
            #[cfg(feature = "lcd")]
            blender: FrameBlender::new(),
            #[cfg(feature = "refresh")]
            force_60hz: setting_value(values, "force_60hz"),
        })
    }

    fn active_rotation(&self) -> Rotation {
        match self.rotation_setting {
            1 => Rotation::None,
            2 => Rotation::Left,
            3 => Rotation::Right,
            4 => Rotation::Flipped,
            _ => self.default_rotation,
        }
    }

    fn audio_transformed(&self) -> bool {
        self.audio_mono || self.audio_lowpass
    }
}

impl Console for Game {
    fn data(&self) -> Vec<u8> {
        self.data.clone()
    }

    fn about(&self) -> (&'static str, String) {
        let rot = match self.active_rotation() {
            Rotation::None => "landscape",
            Rotation::Left => "rotated left",
            Rotation::Right => "rotated right",
            Rotation::Flipped => "flipped 180°",
        };
        let title = self.console.title();
        if title.is_empty() {
            ("System", format!("Atari Lynx ({rot})"))
        } else {
            ("System", format!("Atari Lynx - {title} ({rot})"))
        }
    }

    fn step(&mut self, input: &[Input; PLAYERS]) -> Result<(), String> {
        let buttons = input[0].buttons;
        let joystick = JOY_BITS
            .iter()
            .enumerate()
            .fold(0u8, |all, (i, &bit)| if buttons & (1 << i) != 0 { all | bit } else { all });
        let switches = if buttons & (1 << 8) != 0 { switch::PAUSE } else { 0 };
        let raw_held = Held { joystick, switches };
        let held =
            if self.rotate_input { raw_held.rotated(self.active_rotation()) } else { raw_held };
        self.console.run_frame(held);
        if self.audio_transformed() {
            process_audio(
                self.console.audio(),
                &mut self.sound,
                self.audio_mono,
                self.audio_lowpass,
                &mut self.lowpass_prev,
            );
        }
        Ok(())
    }

    fn reset(&mut self) -> bool {
        self.console.reset();
        self.lowpass_prev = [0; 2];
        #[cfg(feature = "lcd")]
        self.blender.reset();
        true
    }

    fn present(&mut self, screen: &mut Screen<'_>) -> Result<(), String> {
        let rot = self.active_rotation();
        let (w, h) = match rot {
            Rotation::None | Rotation::Flipped => (SCREEN_WIDTH as u32, SCREEN_HEIGHT as u32),
            Rotation::Left | Rotation::Right => (SCREEN_HEIGHT as u32, SCREEN_WIDTH as u32),
        };
        let into = screen.pixels(w, h);
        self.console.write_picture_rgba(rot, into);
        #[cfg(feature = "lcd")]
        {
            self.blender.apply_rgba(into, self.ghosting_mode);
            self.color_corrector.apply_rgba(into);
        }
        Ok(())
    }

    fn square(&self) -> f64 {
        match self.active_rotation() {
            Rotation::None | Rotation::Flipped => SCREEN_WIDTH as f64 / SCREEN_HEIGHT as f64,
            Rotation::Left | Rotation::Right => SCREEN_HEIGHT as f64 / SCREEN_WIDTH as f64,
        }
    }

    fn sound(&self) -> &[i16] {
        if self.audio_transformed() { &self.sound } else { self.console.audio() }
    }

    fn sound_rate(&self) -> f64 {
        self.console.sound_rate()
    }

    fn frame_rate(&self) -> f64 {
        #[cfg(feature = "refresh")]
        match self.force_60hz {
            1 => return 60.0,
            2 => return 75.0,
            _ => {}
        }
        self.console.frame_rate()
    }

    fn set(&mut self, setting: usize, value: i32) {
        let Some(def) = SETTINGS.get(setting) else {
            return;
        };
        match def.name {
            "rotation" => {
                if self.rotation_setting != value {
                    self.rotation_setting = value;
                    #[cfg(feature = "lcd")]
                    self.blender.reset();
                }
            }
            "rotate_input" => self.rotate_input = value != 0,
            "audio_mode" => self.audio_mono = value == 1,
            "audio_lowpass" => {
                self.audio_lowpass = value != 0;
                if !self.audio_lowpass {
                    self.lowpass_prev = [0; 2];
                }
            }
            #[cfg(feature = "lcd")]
            "color_correction" => {
                self.color_corrector
                    .set_profile(ColorProfile::from_lynx_index(value.max(0) as usize));
            }
            #[cfg(feature = "lcd")]
            "lcd_ghosting" => {
                self.ghosting_mode = BlendMode::from_lynx_index(value.max(0) as usize);
                if self.ghosting_mode.is_off() {
                    self.blender.reset();
                }
            }
            #[cfg(feature = "refresh")]
            "force_60hz" => self.force_60hz = value,
            _ => {}
        }
    }

    fn save_state(&mut self) -> Vec<u8> {
        self.console.save_state()
    }

    fn load_state(&mut self, state: &[u8]) -> Result<(), String> {
        self.console.load_state(state)?;
        self.lowpass_prev = [0; 2];
        #[cfg(feature = "lcd")]
        self.blender.reset();
        Ok(())
    }

    fn battery(&self) -> Option<&[u8]> {
        let data = self.console.save_data();
        if data.is_empty() { None } else { Some(data) }
    }

    fn system_ram(&mut self) -> Option<&mut [u8]> {
        Some(&mut self.console.ram)
    }
}

/// The core as a front end takes it.
pub static CORE: Core = Core { emulator: &EMULATOR, opens: Opens::Files };

/// Desktop metadata (icon and desktop entry).
pub const DESKTOP: forge_app::desktop::App = forge_app::desktop::App {
    id: "lynxemu",
    icon: Some(include_bytes!("../../../packaging/linux/lynxemu.png")),
    entry: Some(include_str!("../../../packaging/linux/lynxemu.desktop")),
};

/// Desktop standalone entry point.
#[cfg(not(target_os = "android"))]
pub fn main() -> std::process::ExitCode {
    forge_app::desktop::set(DESKTOP);
    forge_app::standalone::main(&EMULATOR)
}

/// Android entry point.
#[cfg(all(target_os = "android", feature = "activity"))]
#[allow(unsafe_code, reason = "the activity finds the app by this name")]
#[unsafe(no_mangle)]
fn android_main(app: forge_app::standalone::AndroidApp) {
    forge_app::standalone::android_main(&EMULATOR, app);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minimal_bll_rom() -> Vec<u8> {
        let mut rom = vec![0x80, 0x08, 0x02, 0x00, 0x00, 0x10, b'B', b'S', b'9', b'3'];
        rom.extend_from_slice(&[0x80, 0xFE]); // BRA -2
        rom
    }

    #[test]
    fn settings_defaults_and_zero_cost_when_off() {
        for s in SETTINGS {
            let expected = if s.name == "rotate_input" { 1 } else { 0 };
            assert_eq!(s.default, expected, "unexpected default for {}", s.name);
        }
        let defaults: Vec<i32> = SETTINGS.iter().map(|s| s.default).collect();
        let start = Start::for_tests(&defaults);
        let mut game = Game::load(&minimal_bll_rom(), &start).unwrap();

        assert_eq!(game.system_ram().unwrap().len(), 0x10000);
        assert!(game.rotate_input);
        assert!(!game.audio_transformed());
        assert_eq!(game.frame_rate(), game.console.frame_rate());

        #[cfg(feature = "lcd")]
        {
            assert!(game.color_corrector.is_off());
            assert!(!game.color_corrector.has_lut());
            assert!(game.ghosting_mode.is_off());
            assert!(!game.blender.has_history());
        }
    }

    #[test]
    fn rotation_refresh_and_audio_transforms_work() {
        let defaults: Vec<i32> = SETTINGS.iter().map(|s| s.default).collect();
        let start = Start::for_tests(&defaults);
        let mut game = Game::load(&minimal_bll_rom(), &start).unwrap();
        let idx = |name: &str| SETTINGS.iter().position(|s| s.name == name).unwrap();

        game.set(idx("rotation"), 4);
        assert_eq!(game.active_rotation(), Rotation::Flipped);
        assert_eq!(game.square(), SCREEN_WIDTH as f64 / SCREEN_HEIGHT as f64);

        #[cfg(feature = "refresh")]
        {
            game.set(idx("force_60hz"), 1);
            assert_eq!(game.frame_rate(), 60.0);
            game.set(idx("force_60hz"), 2);
            assert_eq!(game.frame_rate(), 75.0);
            game.set(idx("force_60hz"), 0);
            assert_eq!(game.frame_rate(), game.console.frame_rate());
        }

        let src = [10_000i16, -2_000, 10_000, -2_000];
        let mut dst = Vec::new();
        let mut prev = [0i32; 2];
        process_audio(&src, &mut dst, true, false, &mut prev);
        assert_eq!(dst, [4_000, 4_000, 4_000, 4_000]);

        process_audio(&src, &mut dst, false, true, &mut prev);
        assert!(dst[0] > 0 && dst[0] < 10_000);
        assert!(dst[1] < 0 && dst[1] > -2_000);
    }
}
