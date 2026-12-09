//! The lynxemu compatibility lab: forge's lab of stepped consoles for the Atari Lynx.
#![forbid(unsafe_code)]

use std::path::Path;
use std::process::ExitCode;

use forge_app::files;
use forge_sweep::serde_json::json;
use forge_sweep::{Buttons, Lab, Machine, NotStarted, Notes, Picture};
use lynxemu_core::input::{joy, switch};
use lynxemu_core::{Input, Lynx, Rotation};

/// Cartridge file extensions recognised on disk and inside `.zip` archives.
const GAMES: &[&str] = &["lnx", "lyx", "o"];

static LAB: Lab = Lab {
    emulator: "lynxemu",
    system: "lynx",
    commit: env!("LAB_COMMIT"),
    games: include_str!("../games.tsv"),
    kinds: GAMES,
    identify,
    start,
};

fn identify(path: &Path) -> Result<String, String> {
    Ok(lynxemu_core::lab::identify(&files::read_game(path, GAMES)?))
}

fn start(path: &Path) -> Result<Box<dyn Machine>, NotStarted> {
    let game = files::read_game(path, GAMES).map_err(|_| NotStarted::File)?;
    let console = Lynx::load(&game).map_err(|e| NotStarted::Game(e.to_string()))?;
    let rotation = lynxemu_core::lab::preferred_rotation(console.rotation(), &game);
    Ok(Box::new(Console { console, rotation }))
}

struct Console {
    console: Lynx,
    rotation: Rotation,
}

/// Maps the lab's 7 buttons onto Atari Lynx controls:
/// - `start` -> Pause (`SWITCHES.0`)
/// - `yes` -> A (`JOYSTICK.0`, starts most Lynx titles)
/// - `no` -> B (`JOYSTICK.1`)
/// - directions -> Lynx D-pad (rotated to match the game's declared screen orientation)
fn held(buttons: Buttons) -> Input {
    let Buttons { start, yes, no, right, left, up, down } = buttons;
    let joystick = [
        (up, joy::UP),
        (down, joy::DOWN),
        (left, joy::LEFT),
        (right, joy::RIGHT),
        (yes, joy::A),
        (no, joy::B),
    ]
    .into_iter()
    .fold(0u8, |all, (on, bit)| if on { all | bit } else { all });
    let switches = if start { switch::PAUSE } else { 0 };
    Input { joystick, switches }
}

impl Machine for Console {
    fn rate(&self) -> f64 {
        self.console.frame_rate()
    }

    fn run_frame(&mut self, buttons: Buttons) -> Result<(), String> {
        let input = held(buttons).rotated(self.rotation);
        self.console.run_frame(input);
        Ok(())
    }

    fn picture(&self) -> Picture {
        let (width, height, rgb) = self.console.picture_rgb(self.rotation);
        Picture { width, height, rgb }
    }

    fn save_state(&mut self) -> Vec<u8> {
        self.console.save_state()
    }

    fn load_state(&mut self, state: &[u8]) -> Result<(), String> {
        self.console.load_state(state)
    }

    fn notes(&self) -> Option<Notes> {
        let what = json!({
            "format": format!("{:?}", self.console.cart.format),
            "rotation": format!("{:?}", self.rotation),
            "boot_verified": self.console.boot_result.verified,
            "scbs_drawn": self.console.suzy.scbs_drawn,
            "rom_reads": self.console.rom_access_count,
        });
        Some(Notes { look: false, what })
    }
}

fn main() -> ExitCode {
    forge_sweep::main(&LAB)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_list_is_valid() {
        forge_sweep::games::check(LAB.games).unwrap();
    }

    #[test]
    fn each_button_is_its_own() {
        let press = |change: fn(&mut Buttons)| {
            let mut b = Buttons::default();
            change(&mut b);
            held(b)
        };
        let all = [
            press(|b| b.start = true),
            press(|b| b.yes = true),
            press(|b| b.no = true),
            press(|b| b.right = true),
            press(|b| b.left = true),
            press(|b| b.up = true),
            press(|b| b.down = true),
        ];
        let mut seen_joy = 0u8;
        let mut seen_sw = 0u8;
        for input in all {
            assert_eq!(input.joystick.count_ones() + input.switches.count_ones(), 1);
            assert_eq!(seen_joy & input.joystick, 0);
            assert_eq!(seen_sw & input.switches, 0);
            seen_joy |= input.joystick;
            seen_sw |= input.switches;
        }
        assert_eq!(seen_joy.count_ones() + seen_sw.count_ones(), 7);
        assert_eq!(held(Buttons::default()), Input::default());
    }
}
