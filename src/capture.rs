//! Capture modes, mode choice and frame decoding.
//!
//! Cheap cards advertise rates they do not deliver (an MS2109 lists 60 fps at every size but sends 30 above 720p,
//! padding with empty JPEG frames), so modes are measured instead of trusted.

use crate::Res;
use std::fmt;
use std::time::{Duration, Instant};
use v4l::buffer::Type;
use v4l::io::mmap::Stream;
use v4l::io::traits::CaptureStream;
use v4l::video::capture::Parameters;
use v4l::video::Capture;
use v4l::{Device, FourCC};
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;
use zune_jpeg::JpegDecoder;

/// MJPEG frames smaller than this are padding, not pictures.
const PAD_MAX: usize = 1024;
/// The slowest real frame rate at which a larger picture is still preferred over a faster, smaller one.
const MIN_FPS: f64 = 28.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mode {
    pub w: u32,
    pub h: u32,
    /// Advertised frames per second.
    pub fps: u32,
    pub jpeg: bool,
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let format = if self.jpeg { "MJPEG" } else { "YUYV" };
        write!(f, "{}x{} {format} @ {} fps", self.w, self.h, self.fps)
    }
}

fn fourcc(jpeg: bool) -> FourCC {
    FourCC::new(if jpeg { b"MJPG" } else { b"YUYV" })
}

fn list(dev: &Device) -> Vec<Mode> {
    let mut modes = Vec::new();
    for jpeg in [true, false] {
        for size in dev.enum_framesizes(fourcc(jpeg)).unwrap_or_default() {
            for d in size.size.to_discrete() {
                for i in dev.enum_frameintervals(fourcc(jpeg), d.width, d.height).unwrap_or_default() {
                    if let v4l::frameinterval::FrameIntervalEnum::Discrete(f) = &i.interval {
                        let fps = (f.denominator as f64 / f.numerator.max(1) as f64).round() as u32;
                        modes.push(Mode { w: d.width, h: d.height, fps, jpeg });
                    }
                }
            }
        }
    }
    modes
}

/// The order modes are tried in: sizes that fit the screen, in the screen's shape first (HDMI sources are widescreen,
/// so a 4:3 mode would distort them), then largest, then MJPEG, then fastest.
pub fn rank(modes: &mut Vec<Mode>, screen: (u32, u32)) {
    let fits = |m: &Mode| m.w <= screen.0 && m.h <= screen.1;
    if modes.iter().any(|m| fits(m) && m.fps >= 20) {
        modes.retain(|m| fits(m));
    }
    modes.retain(|m| m.fps >= 20);
    let shape = screen.0 as f64 / screen.1.max(1) as f64;
    let same_shape = |m: &Mode| (m.w as f64 / m.h.max(1) as f64 - shape).abs() < 0.05;
    modes.sort_by(|a, b| {
        same_shape(b)
            .cmp(&same_shape(a))
            .then((b.w * b.h).cmp(&(a.w * a.h)))
            .then(b.jpeg.cmp(&a.jpeg))
            .then(b.fps.cmp(&a.fps))
    });
    modes.dedup();
}

pub fn open_stream<'a>(dev: &'a mut Device, m: &Mode) -> Res<Stream<'a>> {
    let mut f = dev.format()?;
    (f.width, f.height, f.fourcc) = (m.w, m.h, fourcc(m.jpeg));
    dev.set_format(&f)?;
    dev.set_params(&Parameters::with_fps(m.fps.max(1)))?;
    let mut stream = Stream::with_buffers(dev, Type::VideoCapture, 4)?;
    // Without a timeout an idle card would block forever, and the program could not quit.
    stream.set_timeout(Duration::from_secs(1));
    Ok(stream)
}

pub fn is_picture(m: &Mode, bytes: usize) -> bool {
    if m.jpeg {
        bytes >= PAD_MAX
    } else {
        bytes >= (m.w * m.h * 2) as usize
    }
}

/// Real pictures per second; 0 when nothing arrives (no HDMI signal).
fn measure(dev: &mut Device, m: &Mode) -> f64 {
    let Ok(mut stream) = open_stream(dev, m) else { return 0.0 };
    let deadline = Instant::now() + Duration::from_millis(1500);
    let (mut n, mut start) = (0u32, Instant::now());
    while n < 18 && Instant::now() < deadline {
        let Ok((raw, meta)) = stream.next() else { break };
        if !is_picture(m, (meta.bytesused as usize).min(raw.len())) {
            continue;
        }
        n += 1;
        if n == 3 {
            start = Instant::now(); // frames just after a mode switch can be stale
        }
    }
    if n > 3 {
        (n - 3) as f64 / start.elapsed().as_secs_f64()
    } else {
        0.0
    }
}

/// The best mode: the first in rank order that really delivers `MIN_FPS`, else the one that delivers the most.
pub fn choose(path: &str, screen: (u32, u32), forced: Option<(u32, u32, Option<u32>)>) -> Res<Mode> {
    let mut dev = Device::with_path(path)?;
    let mut modes = list(&dev);
    if let Some((w, h, fps)) = forced {
        modes.retain(|m| m.w == w && m.h == h && fps.map_or(true, |f| m.fps == f));
        modes.sort_by(|a, b| b.jpeg.cmp(&a.jpeg).then(b.fps.cmp(&a.fps)));
        return modes.first().copied().ok_or(format!("the card has no {w}x{h} mode at that rate").into());
    }
    rank(&mut modes, screen);
    let top = *modes.first().ok_or("the card offers no MJPEG or YUYV mode")?;
    let mut best = (0.0, top);
    let mut tried_sizes = 0;
    let mut i = 0;
    while i < modes.len() && tried_sizes < 6 {
        // All advertised rates of one size and format are measured together.
        let first = modes[i];
        let mut size_best = (0.0, first);
        while i < modes.len() && (modes[i].w, modes[i].h, modes[i].jpeg) == (first.w, first.h, first.jpeg) {
            let m = modes[i];
            i += 1;
            if m.fps < 25 || (size_best.0 >= MIN_FPS && m.fps < 30) {
                continue;
            }
            let real = measure(&mut dev, &m);
            println!("  {m}: {real:.0} real fps");
            // Within 10 %, the lower requested rate wins: it comes without padding frames.
            if real > size_best.0 * 1.1 || (real >= size_best.0 * 0.9 && m.fps < size_best.1.fps) {
                size_best = (real, m);
            }
            if real == 0.0 {
                break;
            }
        }
        tried_sizes += 1;
        if size_best.0 >= MIN_FPS {
            return Ok(size_best.1);
        }
        if size_best.0 > best.0 * 1.1 {
            best = size_best;
        }
        if best.0 == 0.0 {
            break; // no signal: nothing to compare, take the largest
        }
    }
    Ok(best.1)
}

/// A decoded picture, one 0x00RRGGBB value per pixel.
#[derive(Default)]
pub struct Frame {
    pub pixels: Vec<u32>,
    pub w: usize,
    pub h: usize,
}

/// Decodes one frame; false for a corrupt one (cheap cards emit some when the signal changes).
pub fn decode(m: &Mode, raw: &[u8], out: &mut Frame) -> bool {
    if m.jpeg {
        let opts = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::BGRA);
        let mut dec = JpegDecoder::new_with_options(ZCursor::new(raw), opts);
        if dec.decode_headers().is_err() {
            return false;
        }
        let Some((w, h)) = dec.dimensions() else { return false };
        out.pixels.resize(w * h, 0);
        (out.w, out.h) = (w, h);
        // SAFETY: the byte view covers exactly the pixel buffer. BGRA bytes in a little-endian u32 read 0xAARRGGBB.
        let bytes = unsafe { std::slice::from_raw_parts_mut(out.pixels.as_mut_ptr().cast::<u8>(), w * h * 4) };
        dec.decode_into(bytes).is_ok()
    } else {
        (out.w, out.h) = (m.w as usize, m.h as usize);
        out.pixels.resize(out.w * out.h, 0);
        for (px, yuyv) in out.pixels.chunks_exact_mut(2).zip(raw.chunks_exact(4)) {
            let [y0, u, y1, v] = [yuyv[0], yuyv[1], yuyv[2], yuyv[3]];
            px[0] = rgb(y0, u, v);
            px[1] = rgb(y1, u, v);
        }
        true
    }
}

/// BT.709 limited range, the colour space of HDMI sources.
pub fn rgb(y: u8, u: u8, v: u8) -> u32 {
    let y = 298 * (y as i32 - 16) + 128;
    let (u, v) = (u as i32 - 128, v as i32 - 128);
    let c = |x: i32| (x >> 8).clamp(0, 255) as u32;
    c(y + 459 * v) << 16 | c(y - 55 * u - 136 * v) << 8 | c(y + 541 * u)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(w: u32, h: u32) -> Mode {
        Mode { w, h, fps: 30, jpeg: true }
    }

    #[test]
    fn widescreen_modes_that_fit_come_first() {
        let mut modes = vec![m(1600, 1200), m(1280, 720), m(3840, 2160), m(1920, 1080)];
        rank(&mut modes, (1920, 1080));
        assert_eq!(modes, vec![m(1920, 1080), m(1280, 720)]);
    }

    #[test]
    fn black_and_white_convert() {
        assert_eq!(rgb(16, 128, 128), 0x000000);
        assert_eq!(rgb(235, 128, 128), 0xffffff);
    }
}
