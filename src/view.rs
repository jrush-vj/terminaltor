//! The full-screen window, fed by a capture thread.

use crate::capture::{self, Frame};
use crate::detect::{self, Card};
use crate::{audio, Options, Res};
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use v4l::io::traits::CaptureStream;
use v4l::Device;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Fullscreen, Window, WindowId};

enum Wake {
    Redraw,
    Quit,
}

#[derive(Default)]
struct Shared {
    /// The newest picture; None while there is nothing to show.
    frame: Mutex<Option<Frame>>,
    message: Mutex<&'static str>,
    quit: AtomicBool,
}

impl Shared {
    fn show_message(&self, text: &'static str, wake: &EventLoopProxy<Wake>) {
        *self.message.lock().unwrap() = text;
        *self.frame.lock().unwrap() = None;
        let _ = wake.send_event(Wake::Redraw);
    }
}

/// Streams until the card fails or the program quits.
fn stream_card(card: &Card, screen: (u32, u32), o: &Options, shared: &Shared, wake: &EventLoopProxy<Wake>) -> Res<()> {
    let mode = capture::choose(&card.path, screen, o.mode)?;
    println!("capturing {mode}");
    let mut dev = Device::with_path(&card.path)?;
    let mut stream = capture::open_stream(&mut dev, &mode)?;
    let _audio = if o.no_audio { None } else { audio::start(card.usb).map_err(|e| eprintln!("no sound: {e}")).ok() };
    let mut spare = Frame::default();
    let mut last_picture = Instant::now();
    let mut silent = false;
    while !shared.quit.load(Ordering::Relaxed) {
        match stream.next() {
            Ok((raw, meta)) => {
                let raw = &raw[..(meta.bytesused as usize).min(raw.len())];
                if capture::is_picture(&mode, raw.len()) && capture::decode(&mode, raw, &mut spare) {
                    let mut slot = shared.frame.lock().unwrap();
                    let old = slot.replace(std::mem::take(&mut spare));
                    drop(slot);
                    spare = old.unwrap_or_default();
                    (last_picture, silent) = (Instant::now(), false);
                    let _ = wake.send_event(Wake::Redraw);
                    continue;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {}
            Err(e) => return Err(e.into()),
        }
        if !silent && last_picture.elapsed() > Duration::from_secs(1) {
            silent = true;
            shared.show_message("NO SIGNAL", wake);
        }
    }
    Ok(())
}

/// Keeps going across unplugging and replugging.
fn capture_loop(mut card: Card, screen: (u32, u32), o: Arc<Options>, shared: Arc<Shared>, wake: EventLoopProxy<Wake>) {
    while !shared.quit.load(Ordering::Relaxed) {
        if let Err(e) = stream_card(&card, screen, &o, &shared, &wake) {
            eprintln!("capture: {e}");
            shared.show_message("NO CAPTURE CARD", &wake);
            thread::sleep(Duration::from_secs(2));
            // The card may come back under another /dev/video number.
            if let Ok(found) = detect::pick(o.device.as_deref()) {
                card = found;
            }
        }
    }
}

/// Draws `frame` centred in the window at the largest size that keeps its shape.
fn blit(frame: &Frame, out: &mut [u32], w: usize, h: usize) {
    out.fill(0);
    let (dw, dh) = if w * frame.h <= h * frame.w { (w, w * frame.h / frame.w) } else { (h * frame.w / frame.h, h) };
    let (x0, y0) = ((w - dw) / 2, (h - dh) / 2);
    let columns: Vec<usize> = (0..dw).map(|x| x * frame.w / dw).collect();
    for y in 0..dh {
        let row = &frame.pixels[(y * frame.h / dh) * frame.w..][..frame.w];
        let line = &mut out[(y0 + y) * w + x0..][..dw];
        if dw == frame.w {
            line.copy_from_slice(row);
        } else {
            for (px, &x) in line.iter_mut().zip(&columns) {
                *px = row[x];
            }
        }
    }
}

/// 5x7 capitals, only the letters the two messages use.
fn glyph(c: char) -> [u8; 7] {
    match c {
        'N' => [17, 25, 21, 19, 17, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'G' => [14, 17, 16, 23, 17, 17, 15],
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        _ => [0; 7],
    }
}

fn draw_message(text: &str, out: &mut [u32], w: usize, h: usize) {
    out.fill(0);
    let cells = text.len() * 6;
    let scale = (w / (cells + 2)).min(h / 9).min(14);
    if scale == 0 {
        return;
    }
    let (x0, y0) = ((w - cells * scale) / 2, (h - 7 * scale) / 2);
    for (i, c) in text.chars().enumerate() {
        for (ry, bits) in glyph(c).iter().enumerate() {
            for rx in (0..5).filter(|rx| bits & (16 >> rx) != 0) {
                for dy in 0..scale {
                    let start = (y0 + ry * scale + dy) * w + x0 + (i * 6 + rx) * scale;
                    out[start..start + scale].fill(0x8a8a8a);
                }
            }
        }
    }
}

type Surface = softbuffer::Surface<Rc<Window>, Rc<Window>>;

struct App {
    shared: Arc<Shared>,
    windowed: bool,
    window: Option<(Rc<Window>, Surface)>,
    error: Option<String>,
}

impl App {
    fn open(&self, el: &ActiveEventLoop) -> Res<(Rc<Window>, Surface)> {
        let attributes = Window::default_attributes()
            .with_title("terminaltor")
            .with_inner_size(LogicalSize::new(1280.0, 720.0))
            .with_fullscreen((!self.windowed).then(|| Fullscreen::Borderless(None)));
        let window = Rc::new(el.create_window(attributes)?);
        window.set_cursor_visible(false);
        let context = softbuffer::Context::new(window.clone()).map_err(|e| e.to_string())?;
        let surface = softbuffer::Surface::new(&context, window.clone()).map_err(|e| e.to_string())?;
        Ok((window, surface))
    }

    fn draw(&mut self) -> Res<()> {
        let Some((window, surface)) = self.window.as_mut() else { return Ok(()) };
        let size = window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else { return Ok(()) };
        surface.resize(w, h).map_err(|e| e.to_string())?;
        let mut buffer = surface.buffer_mut().map_err(|e| e.to_string())?;
        let (w, h) = (size.width as usize, size.height as usize);
        match self.shared.frame.lock().unwrap().as_ref() {
            Some(frame) => blit(frame, &mut buffer, w, h),
            None => draw_message(*self.shared.message.lock().unwrap(), &mut buffer, w, h),
        }
        buffer.present().map_err(|e| e.to_string())?;
        Ok(())
    }
}

impl ApplicationHandler<Wake> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        match self.open(el) {
            Ok(w) => self.window = Some(w),
            Err(e) => {
                self.error = Some(e.to_string());
                el.exit();
            }
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, wake: Wake) {
        match wake {
            Wake::Redraw => {
                if let Some((window, _)) = &self.window {
                    window.request_redraw();
                }
            }
            Wake::Quit => el.exit(),
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(_) | WindowEvent::RedrawRequested => {
                if let Err(e) = self.draw() {
                    self.error = Some(e.to_string());
                    el.exit();
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !event.repeat => {
                match event.logical_key.as_ref() {
                    Key::Named(NamedKey::Escape) | Key::Character("q" | "Q") => el.exit(),
                    Key::Character("f" | "F") => {
                        if let Some((window, _)) = &self.window {
                            let full = window.fullscreen().is_some();
                            window.set_fullscreen((!full).then(|| Fullscreen::Borderless(None)));
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

pub fn run(card: Card, screen: (u32, u32), o: Options) -> Res<()> {
    let event_loop = EventLoop::<Wake>::with_user_event().build()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let shared = Arc::new(Shared::default());
    *shared.message.lock().unwrap() = "NO SIGNAL";
    // Ctrl+C and `kill` end the program through the window loop, so the sound links are removed.
    let stop = event_loop.create_proxy();
    ctrlc::set_handler(move || {
        let _ = stop.send_event(Wake::Quit);
    })?;
    let windowed = o.windowed;
    let capture = thread::spawn({
        let (shared, wake) = (shared.clone(), event_loop.create_proxy());
        let o = Arc::new(o);
        move || capture_loop(card, screen, o, shared, wake)
    });
    let mut app = App { shared: shared.clone(), windowed, window: None, error: None };
    event_loop.run_app(&mut app)?;
    shared.quit.store(true, Ordering::Relaxed);
    capture.join().map_err(|_| "the capture thread crashed")?;
    app.error.map_or(Ok(()), |e| Err(e.into()))
}
