//! Device discovery and the virtual mouse. Everything here touches the system.

use std::io;
use std::path::PathBuf;

use evdev::{
    AbsInfo, AbsoluteAxisCode, AttributeSet, Device, KeyCode, RelativeAxisCode, UinputAbsSetup,
    uinput::VirtualDevice,
};

use crate::scroll::{ABS_MAX, PenState};

const WACOM_VENDOR: u16 = 0x056a;
const MOUSE_NAME: &str = "Pen Scroll Virtual Mouse";

/// A pen found on the system. It is only read, never grabbed, so drawing is
/// unaffected.
pub struct Pen {
    pub device: Device,
    pub path: PathBuf,
}

impl Pen {
    pub fn name(&self) -> &str {
        self.device.name().unwrap_or("unknown")
    }
}

/// What the pen reports about itself when the scroller starts.
#[derive(Debug, Clone, Copy)]
pub struct PenInfo {
    pub x: AbsInfo,
    pub y: AbsInfo,
    pub state: PenState,
}

/// Finds the first Wacom device that has `BTN_TOOL_PEN`. `BTN_STYLUS` is not
/// used, because the tablet's Pad device also advertises it.
pub fn find_pen() -> Option<Pen> {
    evdev::enumerate().find_map(|(path, device)| {
        let is_pen = device.input_id().vendor() == WACOM_VENDOR
            && device
                .supported_keys()
                .is_some_and(|keys| keys.contains(KeyCode::BTN_TOOL_PEN));
        is_pen.then_some(Pen { device, path })
    })
}

/// Reads the pen's axes and whether it is in range from the kernel.
pub fn read_pen_info(device: &Device) -> io::Result<PenInfo> {
    let mut x = None;
    let mut y = None;
    for (code, info) in device.get_absinfo()? {
        if code == AbsoluteAxisCode::ABS_X {
            x = Some(info);
        } else if code == AbsoluteAxisCode::ABS_Y {
            y = Some(info);
        }
    }
    let (Some(x), Some(y)) = (x, y) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the pen has no ABS_X or ABS_Y axis",
        ));
    };
    let in_range = device.get_key_state()?.contains(KeyCode::BTN_TOOL_PEN);
    Ok(PenInfo {
        x,
        y,
        state: PenState {
            x: x.value(),
            y: y.value(),
            in_range,
        },
    })
}

/// Creates the virtual absolute mouse that emits the wheel events.
pub fn create_mouse() -> io::Result<VirtualDevice> {
    let axis = AbsInfo::new(0, 0, ABS_MAX, 0, 0, 0);
    let mut buttons = AttributeSet::<KeyCode>::new();
    buttons.insert(KeyCode::BTN_LEFT);
    buttons.insert(KeyCode::BTN_RIGHT);
    buttons.insert(KeyCode::BTN_MIDDLE);
    let mut wheels = AttributeSet::<RelativeAxisCode>::new();
    wheels.insert(RelativeAxisCode::REL_WHEEL);
    wheels.insert(RelativeAxisCode::REL_HWHEEL);
    wheels.insert(RelativeAxisCode::REL_WHEEL_HI_RES);
    wheels.insert(RelativeAxisCode::REL_HWHEEL_HI_RES);

    VirtualDevice::builder()?
        .name(MOUSE_NAME)
        .with_keys(&buttons)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_X, axis))?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_Y, axis))?
        .with_relative_axes(&wheels)?
        .build()
}
