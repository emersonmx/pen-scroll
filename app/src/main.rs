//! Scroll by holding a Wacom pen button and moving the pen (Wayland).
//!
//! The pen is only read, never grabbed, so drawing is unaffected. Scrolling is
//! emitted by a virtual absolute mouse, which is first placed where the pen is.
//! Assumes a single monitor.

mod cli;
mod config;
mod device;
mod focus;
mod scroll;

use std::io;
use std::thread::sleep;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::Parser;
use evdev::{Device, EventSummary, uinput::VirtualDevice};

use cli::Args;
use config::Config;
use scroll::{Geometry, PenScroller};

const RETRY: Duration = Duration::from_secs(2);

fn main() -> Result<()> {
    let args = Args::parse();
    let config = Config::load()?;
    let aspect = config.resolve(&args, None).aspect;
    let mut mouse = device::create_mouse().context("cannot create the virtual mouse")?;
    let mut last_app = None;

    loop {
        let Some(mut pen) = device::find_pen() else {
            sleep(RETRY);
            continue;
        };
        println!("Using {} ({})", pen.name(), pen.path.display());
        if let Some(error) = serve(
            &mut pen.device,
            &mut mouse,
            &args,
            &config,
            aspect,
            &mut last_app,
        )? {
            println!("Pen lost: {error}");
            sleep(RETRY);
        }
    }
}

/// Scrolls with the pen until it fails. A pen failure is returned as `Some`,
/// so the caller can look for the pen again; any other failure is fatal.
///
/// The settings of the focused application are applied on each press of the
/// scroll button, so a focus change during a scroll has no effect.
fn serve(
    pen: &mut Device,
    mouse: &mut VirtualDevice,
    args: &Args,
    config: &Config,
    aspect: f64,
    last_app: &mut Option<String>,
) -> Result<Option<io::Error>> {
    let info = match device::read_pen_info(pen) {
        Ok(info) => info,
        Err(error) => return Ok(Some(error)),
    };
    let geometry = Geometry::new(&info.x, &info.y, aspect)?;
    let settings = config.resolve(args, None).settings;
    let button = settings.button;
    let mut scroller = PenScroller::new(geometry, settings, info.state);

    loop {
        let events = match pen.fetch_events() {
            Ok(events) => events,
            Err(error) => return Ok(Some(error)),
        };
        for event in events {
            if matches!(event.destructure(), EventSummary::Key(_, code, 1) if code == button) {
                let app = focus::focused_app();
                scroller.configure(config.resolve(args, app.as_deref()).settings);
                if app != *last_app {
                    println!("App: {}", app.as_deref().unwrap_or("(none)"));
                    *last_app = app;
                }
            }
            let out = scroller.handle(event);
            if !out.is_empty() {
                mouse
                    .emit(&out)
                    .context("cannot send events to the virtual mouse")?;
            }
        }
    }
}
