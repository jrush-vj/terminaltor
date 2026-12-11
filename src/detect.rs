//! Which USB video device is a capture card (and not a webcam), and how big the screen is.

use crate::Res;
use std::fs;
use v4l::video::Capture;
use v4l::{Device, FourCC};

/// USB vendors whose video devices are capture hardware: MacroSilicon (most cheap HDMI sticks), Elgato, AVerMedia.
const CAPTURE_VENDORS: [u16; 4] = [0x534d, 0x345f, 0x0fd9, 0x07ca];
const CARD_WORDS: [&str; 6] = ["capture", "hdmi", "usb video", "usb3 video", "cam link", "av to usb"];
const WEBCAM_WORDS: [&str; 4] = ["webcam", "camera", "facecam", "integrated"];

#[derive(Debug, Clone)]
pub struct Card {
    pub path: String,
    pub name: String,
    /// USB vendor and product id; None for devices that are not on USB.
    pub usb: Option<(u16, u16)>,
}

pub fn looks_like_capture_card(name: &str, usb: Option<(u16, u16)>) -> bool {
    let Some((vendor, _)) = usb else { return false };
    let name = name.to_lowercase();
    if WEBCAM_WORDS.iter().any(|w| name.contains(w)) {
        return false;
    }
    CAPTURE_VENDORS.contains(&vendor) || CARD_WORDS.iter().any(|w| name.contains(w))
}

fn usb_id(node: &str) -> Option<(u16, u16)> {
    // `device` is the USB interface; its parent is the USB device that carries the ids.
    let dir = fs::canonicalize(format!("/sys/class/video4linux/{node}/device")).ok()?;
    let id = |file: &str| -> Option<u16> {
        u16::from_str_radix(fs::read_to_string(dir.parent()?.join(file)).ok()?.trim(), 16).ok()
    };
    Some((id("idVendor")?, id("idProduct")?))
}

/// Every video node that can deliver pictures in a format we decode.
fn video_devices() -> Vec<Card> {
    let mut found = Vec::new();
    for i in 0..64 {
        let node = format!("video{i}");
        let path = format!("/dev/{node}");
        let Ok(dev) = Device::with_path(&path) else { continue };
        let Ok(caps) = dev.query_caps() else { continue };
        let usable = dev
            .enum_formats()
            .map(|f| f.iter().any(|f| f.fourcc == FourCC::new(b"MJPG") || f.fourcc == FourCC::new(b"YUYV")))
            .unwrap_or(false);
        if usable {
            found.push(Card { path, name: caps.card, usb: usb_id(&node) });
        }
    }
    found
}

pub fn print_list() {
    let all = video_devices();
    if all.is_empty() {
        println!("No usable video devices. Is the card plugged in, and are you in the 'video' group?");
    }
    for c in all {
        let id = c.usb.map_or("not USB".into(), |(v, p)| format!("{v:04x}:{p:04x}"));
        let kind = if looks_like_capture_card(&c.name, c.usb) { "capture card" } else { "other (webcam?)" };
        println!("{:<14} {:<9}  {:<16} {}", c.path, id, kind, c.name);
    }
}

pub fn pick(wanted: Option<&str>) -> Res<Card> {
    let all = video_devices();
    if let Some(path) = wanted {
        let real = fs::canonicalize(path).map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| path.into());
        return all.into_iter().find(|c| c.path == real).ok_or(format!("{path} is not a usable video device").into());
    }
    let others: Vec<String> = all.iter().map(|c| format!("{} ({})", c.path, c.name)).collect();
    all.into_iter().find(|c| looks_like_capture_card(&c.name, c.usb)).ok_or_else(|| {
        let hint = if others.is_empty() {
            String::new()
        } else {
            format!("\nOther video devices: {}. If one of them is your card, use --device PATH.", others.join(", "))
        };
        format!("no capture card found on USB{hint}").into()
    })
}

/// The largest preferred mode among the connected screens, from the kernel; 1920x1080 if it cannot be read.
pub fn screen_size() -> (u32, u32) {
    let mut best: Option<(u32, u32)> = None;
    for entry in fs::read_dir("/sys/class/drm").into_iter().flatten().flatten() {
        let dir = entry.path();
        if fs::read_to_string(dir.join("status")).map_or(true, |s| s.trim() != "connected") {
            continue;
        }
        let modes = fs::read_to_string(dir.join("modes")).unwrap_or_default();
        let size = modes.lines().next().and_then(|l| {
            let (w, h) = l.trim_end_matches('i').split_once('x')?;
            Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))
        });
        if let Some((w, h)) = size {
            if best.map_or(true, |(bw, bh)| w * h > bw * bh) {
                best = Some((w, h));
            }
        }
    }
    best.unwrap_or((1920, 1080))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_and_webcams_are_told_apart() {
        assert!(looks_like_capture_card("USB Video: USB Video", Some((0x534d, 0x2109))));
        assert!(looks_like_capture_card("Cam Link 4K", Some((0x0fd9, 0x0066))));
        assert!(looks_like_capture_card("USB3.0 HDMI Capture", Some((0x1234, 0x0001))));
        assert!(!looks_like_capture_card("Integrated Camera: Integrated C", Some((0x04f2, 0xb7b0))));
        assert!(!looks_like_capture_card("Elgato Facecam", Some((0x0fd9, 0x0078))));
        assert!(!looks_like_capture_card("HDMI Capture", None));
    }
}
