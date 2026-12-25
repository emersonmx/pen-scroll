//! Scroll by holding a Wacom pen button and moving the pen (Wayland).
//!
//! The pen is only read, never grabbed, so drawing is unaffected. Scrolling is
//! emitted by a virtual absolute mouse, which is first placed where the pen is.
//! Assumes a single monitor.

mod cli;
mod device;
mod scroll;

use std::io;
use std::thread::sleep;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::Parser;
use evdev::{Device, uinput::VirtualDevice};

use cli::{Args, ScrollMode};
use scroll::{Geometry, PenScroller, Settings};

const RETRY: Duration = Duration::from_secs(2);

fn main() -> Result<()> {
    let args = Args::parse();
    let mut mouse = device::create_mouse().context("cannot create the virtual mouse")?;
    let settings = Settings {
        button: args.button.key_code(),
        mm_per_notch: args.mm_per_notch,
        natural: args.scroll_mode == ScrollMode::Natural,
        vertical: args.scroll_axis.vertical(),
        horizontal: args.scroll_axis.horizontal(),
    };

    loop {
        let Some(mut pen) = device::find_pen() else {
            sleep(RETRY);
            continue;
        };
        println!("Using {} ({})", pen.name(), pen.path.display());
        if let Some(error) = serve(&mut pen.device, &mut mouse, settings, args.aspect)? {
            println!("Pen lost: {error}");
            sleep(RETRY);
        }
    }
}

/// Scrolls with the pen until it fails. A pen failure is returned as `Some`,
/// so the caller can look for the pen again; any other failure is fatal.
fn serve(
    pen: &mut Device,
    mouse: &mut VirtualDevice,
    settings: Settings,
    aspect: f64,
) -> Result<Option<io::Error>> {
    let info = match device::read_pen_info(pen) {
        Ok(info) => info,
        Err(error) => return Ok(Some(error)),
    };
    let geometry = Geometry::new(&info.x, &info.y, aspect)?;
    let mut scroller = PenScroller::new(geometry, settings, info.state);

    loop {
        let events = match pen.fetch_events() {
            Ok(events) => events,
            Err(error) => return Ok(Some(error)),
        };
        for event in events {
            let out = scroller.handle(event);
            if !out.is_empty() {
                mouse
                    .emit(&out)
                    .context("cannot send events to the virtual mouse")?;
            }
        }
    }
}
