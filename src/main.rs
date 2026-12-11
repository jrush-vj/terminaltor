//! terminaltor: find a USB HDMI capture card and show it full screen, with its sound.

mod audio;
mod capture;
mod detect;
mod view;

use std::os::unix::process::CommandExt;
use std::process::{Command, ExitCode};

const HELP: &str = "terminaltor - show a USB HDMI capture card full screen

Usage: terminaltor [options]

  --list              show the video devices found and which are capture cards
  --probe             measure the capture modes and exit (no window)
  --device PATH       use this device, e.g. /dev/video0
  --mode WxH[@FPS]    force a capture size, e.g. 1280x720@60
  --windowed          start in a window instead of full screen
  --no-audio          video only
  -h, --help          this text
  -V, --version       version

Keys: Esc or Q quits, F toggles full screen.";

#[derive(Default)]
pub struct Options {
    pub device: Option<String>,
    pub mode: Option<(u32, u32, Option<u32>)>,
    pub windowed: bool,
    pub no_audio: bool,
    list: bool,
    probe: bool,
}

pub type Res<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

fn parse_mode(s: &str) -> Option<(u32, u32, Option<u32>)> {
    let (size, fps) = match s.split_once('@') {
        Some((a, b)) => (a, Some(b.parse().ok()?)),
        None => (s, None),
    };
    let (w, h) = size.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?, fps))
}

fn parse(args: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
    let mut o = Options::default();
    let mut args = args;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--list" => o.list = true,
            "--probe" => o.probe = true,
            "--windowed" => o.windowed = true,
            "--no-audio" => o.no_audio = true,
            "--device" => o.device = Some(args.next().ok_or("--device needs a path")?),
            "--mode" => {
                let v = args.next().ok_or("--mode needs WxH[@FPS]")?;
                o.mode = Some(parse_mode(&v).ok_or(format!("bad mode: {v}"))?);
            }
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(None);
            }
            "-V" | "--version" => {
                println!("terminaltor {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            _ => return Err(format!("unknown option: {a}")),
        }
    }
    Ok(Some(o))
}

/// From a bare text console there is no display server: start one just for the viewer.
fn relaunch_in_cage() -> Res<()> {
    let empty = |k: &str| std::env::var_os(k).map_or(true, |v| v.is_empty());
    if !empty("WAYLAND_DISPLAY") || !empty("DISPLAY") {
        return Ok(());
    }
    let err = Command::new("cage").arg("-s").arg("--").arg(std::env::current_exe()?).args(std::env::args_os().skip(1)).exec();
    Err(format!(
        "no graphical session found, and the 'cage' kiosk compositor could not be started ({err}).\n\
         Run terminaltor from your desktop, or install cage and run it from a local text console."
    )
    .into())
}

fn run(o: Options) -> Res<()> {
    if o.list {
        detect::print_list();
        return Ok(());
    }
    let card = detect::pick(o.device.as_deref())?;
    println!("capture card: {} ({})", card.name, card.path);
    let screen = detect::screen_size();
    if o.probe {
        let mode = capture::choose(&card.path, screen, o.mode)?;
        println!("would capture {mode}");
        return Ok(());
    }
    relaunch_in_cage()?;
    view::run(card, screen, o)
}

fn main() -> ExitCode {
    let options = match parse(std::env::args().skip(1)) {
        Ok(Some(o)) => o,
        Ok(None) => return ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}\n\n{HELP}");
            return ExitCode::from(2);
        }
    };
    match run(options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("terminaltor: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_parse() {
        assert_eq!(parse_mode("1280x720"), Some((1280, 720, None)));
        assert_eq!(parse_mode("1920x1080@60"), Some((1920, 1080, Some(60))));
        assert_eq!(parse_mode("1080p"), None);
    }
}
