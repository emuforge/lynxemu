//! lynxemu's standalone mode. The app is forge's: this describes the Atari Lynx
//! and joins its core to it.
#![deny(unsafe_code)]

use std::path::Path;

use forge_app::files;
use forge_app::screen::Screen;
use forge_app::standalone::{
    Button, Console, Core, Emulator, Input, Opens, PLAYERS, Setting, Start, Values,
};
use lynxemu_core::input::{joy, switch};
use lynxemu_core::{Input as Held, Lynx, Rotation, SCREEN_HEIGHT, SCREEN_WIDTH};

const fn button(name: &'static str, pad: &'static str) -> Button {
    Button { name, pad }
}

/// File extensions recognised inside archives and on disk.
const EXTENSIONS: &[&str] = &["lnx", "lyx", "o"];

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

static SETTINGS: [Setting; 1] = [Setting {
    name: "rotation",
    label: "Screen Rotation",
    values: Values::Choice(&["Auto", "Landscape", "Left (90° CCW)", "Right (90° CW)"]),
    default: 0,
    at_reset: false,
    on_controls: false,
    excludes: "",
}];

/// What forge-app runs.
pub static EMULATOR: Emulator = Emulator {
    name: "lynxemu",
    version: env!("CARGO_PKG_VERSION"),
    commit: option_env!("EMUFORGE_BUILD_COMMIT"),
    files: &["lnx", "lyx", "o", "zip"],
    buttons: &BUTTONS,
    own_screen: true,
    settings: &SETTINGS,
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
}

impl Game {
    fn open(path: &Path, start: &Start) -> Result<Box<dyn Console>, String> {
        let game = files::read_game(path, EXTENSIONS)?;
        Ok(Box::new(Self::load(&game, start)?))
    }

    fn load(game: &[u8], start: &Start) -> Result<Self, String> {
        let mut console = Lynx::load(game).map_err(|e| e.to_string())?;
        if let Some(saved) = start.battery(game)? {
            console.load_save(&saved);
        }
        let default_rotation = lynxemu_core::lab::preferred_rotation(console.rotation(), game);
        Ok(Self {
            console,
            data: game.to_vec(),
            default_rotation,
            rotation_setting: start.settings()[0],
        })
    }

    fn active_rotation(&self) -> Rotation {
        match self.rotation_setting {
            1 => Rotation::None,
            2 => Rotation::Left,
            3 => Rotation::Right,
            _ => self.default_rotation,
        }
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
        };
        let title = self.console.title();
        if title.is_empty() {
            ("System", format!("Atari Lynx ({rot})"))
        } else {
            ("System", format!("Atari Lynx — {title} ({rot})"))
        }
    }

    fn step(&mut self, input: &[Input; PLAYERS]) -> Result<(), String> {
        let buttons = input[0].buttons;
        let joystick = JOY_BITS
            .iter()
            .enumerate()
            .fold(0u8, |all, (i, &bit)| if buttons & (1 << i) != 0 { all | bit } else { all });
        let switches = if buttons & (1 << 8) != 0 { switch::PAUSE } else { 0 };
        let held = Held { joystick, switches }.rotated(self.active_rotation());
        self.console.run_frame(held);
        Ok(())
    }

    fn reset(&mut self) -> bool {
        self.console.reset();
        true
    }

    fn present(&mut self, screen: &mut Screen<'_>) -> Result<(), String> {
        let rot = self.active_rotation();
        let (w, h) = match rot {
            Rotation::None => (SCREEN_WIDTH as u32, SCREEN_HEIGHT as u32),
            Rotation::Left | Rotation::Right => (SCREEN_HEIGHT as u32, SCREEN_WIDTH as u32),
        };
        let into = screen.pixels(w, h);
        self.console.write_picture_rgba(rot, into);
        Ok(())
    }

    fn square(&self) -> f64 {
        match self.active_rotation() {
            Rotation::None => SCREEN_WIDTH as f64 / SCREEN_HEIGHT as f64,
            Rotation::Left | Rotation::Right => SCREEN_HEIGHT as f64 / SCREEN_WIDTH as f64,
        }
    }

    fn sound(&self) -> &[i16] {
        self.console.audio()
    }

    fn sound_rate(&self) -> f64 {
        self.console.sound_rate()
    }

    fn frame_rate(&self) -> f64 {
        self.console.frame_rate()
    }

    fn set(&mut self, setting: usize, value: i32) {
        if setting == 0 {
            self.rotation_setting = value;
        }
    }

    fn save_state(&mut self) -> Vec<u8> {
        self.console.save_state()
    }

    fn load_state(&mut self, state: &[u8]) -> Result<(), String> {
        self.console.load_state(state)
    }

    fn battery(&self) -> Option<&[u8]> {
        let data = self.console.save_data();
        if data.is_empty() { None } else { Some(data) }
    }
}

/// The core as a front end takes it.
pub static CORE: Core = Core { emulator: &EMULATOR, opens: Opens::Paths(Game::open) };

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
    forge_app::standalone::main_with_paths(&EMULATOR, Game::open)
}

/// Android entry point.
#[cfg(all(target_os = "android", feature = "activity"))]
#[allow(unsafe_code, reason = "the activity finds the app by this name")]
#[unsafe(no_mangle)]
fn android_main(app: forge_app::standalone::AndroidApp) {
    forge_app::standalone::android_main_with_paths(&EMULATOR, Game::open, app);
}
