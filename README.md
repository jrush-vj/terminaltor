# terminaltor

Plug a USB HDMI capture card into a Linux laptop or desktop, run one command, and the machine becomes its screen: full screen, with sound.

```sh
curl -fsSL https://raw.githubusercontent.com/jrush-vj/terminaltor/main/install.sh | sh
terminaltor
```

Use it as a monitor for a TV box, games console, camera, single-board computer or a second PC.

## What it does

1. Scans the USB video devices and picks the capture card, skipping webcams.
2. Measures the card's modes and picks the largest one that fits your screen and really delivers a smooth frame rate. Cheap cards often advertise 60 fps and send 30.
3. Shows it full screen, keeping the picture's shape.
4. Connects the card's sound to your default speakers.
5. Shows `NO SIGNAL` or `NO CAPTURE CARD` when there is nothing to show, and recovers when you plug it back in.

Nothing is recorded, saved or sent anywhere.

Press **Esc** or **Q** to quit, **F** to toggle full screen.

## Options

```
terminaltor --list              show video devices and which are capture cards
terminaltor --probe             measure the modes without opening a window
terminaltor --device /dev/video0
terminaltor --mode 1280x720@60  force a mode
terminaltor --windowed
terminaltor --no-audio
```

## Requirements

- Linux with a Wayland or X11 session. From a bare text console, install [`cage`](https://github.com/cage-kiosk/cage) and terminaltor starts it for you (a local console, not SSH).
- For sound: PipeWire with `pw-link` and `pactl`.
- Permission to read the card, usually membership of the `video` group.

## Which cards work

Tested with a MacroSilicon MS2109 stick (USB id `534d:2109`), the common cheap HDMI-to-USB dongle.

Other UVC capture cards that offer MJPEG or YUYV should work but are untested. If yours is not detected, run `terminaltor --list` and pass `--device`, and please open an issue with that output. Cards that only offer NV12 are not supported yet.

## Build from source

```sh
git clone https://github.com/jrush-vj/terminaltor
cd terminaltor
cargo build --release   # needs Rust and clang
```

## Licence

[MIT](LICENSE)
