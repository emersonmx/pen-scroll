//! Scroll by holding a Wacom pen button and moving the pen (Wayland).
//!
//! The pen is only read, never grabbed, so drawing is unaffected. Scrolling is
//! emitted by a virtual absolute mouse, which is first placed where the pen is.
//! Assumes a single monitor.

mod button_state;
mod cli;
mod click;
mod config;
mod device;
mod focus;
mod instance;
mod scroll;

use std::env;
use std::io::{self, IsTerminal};
use std::thread::sleep;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::Parser;
use evdev::{Device, EventSummary, MiscCode, uinput::VirtualDevice};
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

use cli::Args;
use config::Config;
use scroll::{Geometry, PenScroller};

const RETRY: Duration = Duration::from_secs(2);

/// Logs to stderr, at `info` unless `RUST_LOG` holds a valid filter.
fn init_logging() {
    let filter = env::var("RUST_LOG")
        .ok()
        .filter(|value| !value.is_empty())
        .and_then(|value| EnvFilter::try_new(value).ok())
        .unwrap_or_else(|| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(io::stderr)
        .with_ansi(io::stderr().is_terminal())
        .init();
}

fn main() -> Result<()> {
    let args = Args::parse();
    init_logging();
    let config = Config::load()?;
    let aspect = config.resolve(&args, None).aspect;
    // Held until the program ends; bound to a name so it is not dropped here.
    let _lock = instance::acquire()?;
    let mut mouse = device::create_mouse().context("cannot create the virtual mouse")?;
    let mut last_app = None;

    loop {
        let Some(mut pen) = device::find_pen() else {
            sleep(RETRY);
            continue;
        };
        info!(name = pen.name(), path = %pen.path.display(), "using pen");
        if let Some(error) = serve(
            &mut pen.device,
            &mut mouse,
            &args,
            &config,
            aspect,
            &mut last_app,
        )? {
            warn!(%error, "pen lost");
            sleep(RETRY);
        }
    }
}

/// Scrolls with the pen until it fails. A pen failure is returned as `Some`,
/// so the caller can look for the pen again; any other failure is fatal.
///
/// The settings of the focused application, and whether the extension is
/// suppressing the button's click, are read on each press of the scroll
/// button, so a change during a scroll has no effect.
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
    let resolved = config.resolve(args, None);
    let settings = resolved.settings;
    let button = settings.button;
    let (enabled, except) = config.enabled_overview(args);
    let (vendor, product) = (pen.input_id().vendor(), pen.input_id().product());
    let mut serial = None;
    let mut scroller = PenScroller::new(geometry, settings, info.state);

    loop {
        let events = match pen.fetch_events() {
            Ok(events) => events,
            Err(error) => return Ok(Some(error)),
        };
        for event in events {
            // The extension needs the stylus to find GNOME's settings for it.
            // The tool reports its serial when it comes into range.
            if let EventSummary::Misc(_, MiscCode::MSC_SERIAL, value) = event.destructure()
                && serial != Some(value)
            {
                serial = Some(value);
                button_state::publish(&button_state::State {
                    button,
                    stylus: button_state::stylus_id(value, vendor, product),
                    default_stylus: button_state::default_stylus_id(vendor, product),
                    enabled,
                    restore_interval: resolved.restore_interval,
                    except: &except,
                });
            }
            if matches!(event.destructure(), EventSummary::Key(_, code, 1) if code == button) {
                let app = focus::focused_app();
                scroller.configure(config.resolve(args, app.as_deref()).settings);
                scroller.set_click(click::click_button());
                if app != *last_app {
                    info!(
                        app = app.as_deref().unwrap_or("(none)"),
                        "focused application changed"
                    );
                    *last_app = app;
                }
            }
            // Each frame is its own `emit`, so it ends with its own `SYN_REPORT`.
            for frame in scroller.handle(event) {
                mouse
                    .emit(&frame)
                    .context("cannot send events to the virtual mouse")?;
            }
        }
    }
}
