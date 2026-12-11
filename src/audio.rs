//! The card's sound, linked straight to the default output inside PipeWire (nothing is copied by this process).

use crate::Res;
use std::process::Command;

fn out(cmd: &str, args: &[&str]) -> Res<String> {
    let o = Command::new(cmd).args(args).output().map_err(|e| format!("{cmd}: {e}"))?;
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

/// The name of the recording source that belongs to the same USB device as the video.
fn source_for(listing: &str, usb: (u16, u16)) -> Option<String> {
    let (vendor, product) = (format!("device.vendor.id = \"0x{:04x}\"", usb.0), format!("device.product.id = \"0x{:04x}\"", usb.1));
    listing.split("\nSource #").find_map(|block| {
        let lines: Vec<&str> = block.lines().map(str::trim).collect();
        let name = lines.iter().find_map(|l| l.strip_prefix("Name: "))?;
        let same = lines.contains(&vendor.as_str()) && lines.contains(&product.as_str());
        (same && !name.ends_with(".monitor")).then(|| name.to_string())
    })
}

/// The links are removed when this is dropped.
pub struct Links(Vec<(String, String)>);

impl Drop for Links {
    fn drop(&mut self) {
        for (a, b) in &self.0 {
            let _ = Command::new("pw-link").args(["-d", a, b]).status();
        }
    }
}

pub fn start(usb: Option<(u16, u16)>) -> Res<Links> {
    let usb = usb.ok_or("not a USB device")?;
    let source = source_for(&out("pactl", &["list", "sources"])?, usb).ok_or("the card has no sound input")?;
    let sink = out("pactl", &["get-default-sink"])?.trim().to_string();
    let ports = |flag: &str, node: &str| -> Res<Vec<String>> {
        let prefix = format!("{node}:");
        Ok(out("pw-link", &[flag])?.lines().map(str::trim).filter(|l| l.starts_with(&prefix)).map(String::from).collect())
    };
    let (from, to) = (ports("-o", &source)?, ports("-i", &sink)?);
    if from.is_empty() || to.is_empty() {
        return Err("PipeWire ports not found".into());
    }
    let mut links = Links(Vec::new());
    // Left to left and right to right; a mono card feeds both speakers.
    for (i, dst) in to.iter().take(2).enumerate() {
        let src = &from[i.min(from.len() - 1)];
        if Command::new("pw-link").args([src, dst]).status()?.success() {
            links.0.push((src.clone(), dst.clone()));
        }
    }
    if links.0.is_empty() {
        return Err("pw-link could not connect the card to the speakers".into());
    }
    Ok(links)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_source_of_the_same_usb_device() {
        let listing = "Source #1\n\tName: speakers.monitor\n\t\tdevice.vendor.id = \"0x534d\"\n\t\tdevice.product.id = \"0x2109\"\n\
                       Source #2\n\tName: alsa_input.usb-card\n\t\tdevice.vendor.id = \"0x534d\"\n\t\tdevice.product.id = \"0x2109\"\n";
        assert_eq!(source_for(listing, (0x534d, 0x2109)).as_deref(), Some("alsa_input.usb-card"));
        assert_eq!(source_for(listing, (0x0fd9, 0x0066)), None);
    }
}
