<p align="center">
  <img src="assets/banner.svg" alt="terminaltor: your Linux machine as an HDMI screen" width="100%">
</p>

<p align="center">
  <a href="https://github.com/jrush-vj/terminaltor/actions/workflows/build.yml"><img src="https://github.com/jrush-vj/terminaltor/actions/workflows/build.yml/badge.svg?branch=main" alt="build"></a>
  <a href="https://github.com/jrush-vj/terminaltor/releases/latest"><img src="https://img.shields.io/github/v/release/jrush-vj/terminaltor?color=37e2d5" alt="latest release"></a>
  <img src="https://img.shields.io/badge/platform-Linux-8b7bff" alt="Linux">
  <img src="https://img.shields.io/badge/arch-x86__64%20%7C%20aarch64-555" alt="x86_64 and aarch64">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-MIT-blue" alt="MIT licence"></a>
</p>

<p align="center">
  Plug in a USB HDMI capture card, run one command, and your laptop or desktop becomes the screen.<br>
  Full screen, with sound.
</p>

## 🚀 Quick start

```sh
curl -fsSL https://raw.githubusercontent.com/jrush-vj/terminaltor/main/install.sh | sh
terminaltor
```

Handy as a monitor for a TV box, games console, camera, single-board computer or second PC.

## ✨ What it does

| | |
|---|---|
| 🔍 **Finds the card** | Scans the USB video devices and skips your webcam. |
| 📐 **Picks the best mode** | Measures real frame rates instead of trusting the card. Many advertise 60 fps and send 30. |
| 🖥️ **Goes full screen** | Largest mode that fits your display, shape preserved. |
| 🔊 **Plays the sound** | Routes the card's audio to your default speakers. |
| 🔌 **Survives replugging** | Shows `NO SIGNAL` or `NO CAPTURE CARD`, then carries on. |
| 🔒 **Stays local** | Nothing is recorded, saved or sent anywhere. |

```mermaid
flowchart LR
    A[HDMI source] -->|HDMI| B[USB capture card]
    B -->|video| C[terminaltor]
    C --> D[Full-screen window]
    B -->|audio| E[PipeWire] --> F[Speakers]
```

## ⌨️ Controls and options

**Esc** or **Q** quits. **F** toggles full screen.

| Command | Does |
|---|---|
| `terminaltor` | Find the card and show it |
| `terminaltor --list` | List video devices and which are capture cards |
| `terminaltor --probe` | Measure the modes without opening a window |
| `terminaltor --device /dev/video0` | Use a specific device |
| `terminaltor --mode 1280x720@60` | Force a capture mode |
| `terminaltor --windowed` | Start in a window |
| `terminaltor --no-audio` | Video only |

## 📦 Requirements

- Linux with a Wayland or X11 session. From a bare text console, install [`cage`](https://github.com/cage-kiosk/cage) and terminaltor starts it for you (a local console, not SSH).
- For sound: PipeWire with `pw-link` and `pactl`.
- Permission to read the card, usually membership of the `video` group.

## 🎛️ Which cards work

| Card | Status |
|---|---|
| MacroSilicon MS2109 (`534d:2109`), the common cheap HDMI-to-USB stick | ✅ Tested |
| Other UVC cards offering MJPEG or YUYV | 🟡 Should work, untested |
| Cards offering only NV12 | ❌ Not yet |

Card not detected? Run `terminaltor --list`, pass `--device`, and [open an issue](https://github.com/jrush-vj/terminaltor/issues/new) with the output.

## 🛠️ Build from source

```sh
git clone https://github.com/jrush-vj/terminaltor
cd terminaltor
cargo build --release   # needs Rust and clang
```

## 📄 Licence

[MIT](LICENSE). Contributions and test reports for other cards are welcome.
