//! `lux-shell screen on` and `screen off`: the power of every screen, through
//! wlr-output-power-management. session/lux-lock turns a locked screen off
//! with it after a while. `screen off` stays until the next input and turns
//! them on again: swayidle would forget to, if something starts holding off
//! idle while they are dark. The login screen, which has no swayidle, turns
//! them off itself (`rest`).

use std::cell::Cell;
use std::collections::HashMap;
use std::error::Error;
use std::time::{Duration, Instant};

use wayland_client::backend::ObjectId;
use wayland_client::globals::{GlobalList, GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::{wl_output::WlOutput, wl_registry};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, delegate_noop, event_created_child,
};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{self, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};
use wayland_protocols_wlr::output_management::v1::client::{
    zwlr_output_head_v1::{self, ZwlrOutputHeadV1},
    zwlr_output_manager_v1::{self, ZwlrOutputManagerV1},
    zwlr_output_mode_v1::{self, ZwlrOutputModeV1},
};
use wayland_protocols_wlr::output_power_management::v1::client::{
    zwlr_output_power_manager_v1::ZwlrOutputPowerManagerV1,
    zwlr_output_power_v1::{Mode, ZwlrOutputPowerV1},
};

use crate::wayland_source;

/// "screen on" is `Some(true)`, "screen off" `Some(false)`.
pub fn parse(words: &str) -> Option<bool> {
    match words {
        "screen on" => Some(true),
        "screen off" => Some(false),
        _ => None,
    }
}

/// Turn the screens on, or off until the next input.
pub fn run(on: bool) -> Result<(), Box<dyn Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<State>(&connection)?;
    let handle = queue.handle();
    let mut state = State::default();
    if !on {
        // Watching starts before the screens go dark, so no input is missed.
        // Version 2 has the kind that something holding off idle, such as a
        // video behind the lock screen, doesn't touch.
        let notifier: ExtIdleNotifierV1 = globals.bind(&handle, 2..=2, ())?;
        let seat: WlSeat = globals.bind(&handle, 1..=1, ())?;
        notifier.get_input_idle_notification(0, &seat, &handle, ());
        set_power(&globals, &handle, Mode::Off)?;
        while !state.input {
            queue.blocking_dispatch(&mut state)?;
        }
    }
    set_power(&globals, &handle, Mode::On)?;
    // Until the compositor has done it.
    queue.roundtrip(&mut state)?;
    Ok(())
}

/// Turn the screens off whenever there was no input for this long, and on at
/// the next. `tell` hears of it: true before they go dark, false once they're
/// on. Only returns when it can't go on.
pub fn rest(after: Duration, tell: impl Fn(bool)) -> Result<(), Box<dyn Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<State>(&connection)?;
    let handle = queue.handle();
    let mut state = State::default();
    let notifier: ExtIdleNotifierV1 = globals.bind(&handle, 2..=2, ())?;
    let seat: WlSeat = globals.bind(&handle, 1..=1, ())?;
    let after = u32::try_from(after.as_millis())?;
    notifier.get_input_idle_notification(after, &seat, &handle, ());
    loop {
        while !state.idle {
            queue.blocking_dispatch(&mut state)?;
        }
        tell(true);
        set_power(&globals, &handle, Mode::Off)?;
        state.input = false;
        while !state.input {
            queue.blocking_dispatch(&mut state)?;
        }
        set_power(&globals, &handle, Mode::On)?;
        queue.roundtrip(&mut state)?;
        tell(false);
    }
}

/// Call `tell` with true when there was no input for this long, and with false at the
/// next. What holds off idle, such as a video, makes no difference.
pub fn watch_input(after: Duration, tell: impl Fn(bool) + 'static) -> Result<(), Box<dyn Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<State>(&connection)?;
    let handle = queue.handle();
    let mut state = State::default();
    let notifier: ExtIdleNotifierV1 = globals.bind(&handle, 2..=2, ())?;
    let seat: WlSeat = globals.bind(&handle, 1..=1, ())?;
    notifier.get_input_idle_notification(u32::try_from(after.as_millis())?, &seat, &handle, ());
    queue.roundtrip(&mut state)?;
    let last = Cell::new(false);
    wayland_source::attach("input", connection, queue, state, move |state| {
        if last.replace(state.idle) != state.idle {
            tell(state.idle);
        }
    })?;
    Ok(())
}

/// Call `lit` when a screen that was dark is on again, with the time it went
/// dark (now, for one that already is).
pub fn watch_lit(lit: impl Fn(Instant) + 'static) -> Result<(), Box<dyn Error>> {
    watch(move |lights| lights.lit.drain(..).for_each(&lit))
}

/// Call `tell` with true when no screen is on any more, and with false when one
/// is again.
pub fn watch_dark(tell: impl Fn(bool) + 'static) -> Result<(), Box<dyn Error>> {
    let last = Cell::new(false);
    watch(move |lights| {
        let dark = lights.all_dark();
        if last.replace(dark) != dark {
            tell(dark);
        }
    })
}

/// Call `changed` with the screens now, and after every change. Through
/// wlr-output-management: only one program at a time may have a screen's
/// wlr-output-power.
fn watch(changed: impl Fn(&mut Lights) + 'static) -> Result<(), Box<dyn Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<Lights>(&connection)?;
    globals.bind::<ZwlrOutputManagerV1, _, _>(&queue.handle(), 1..=4, ())?;
    let mut lights = Lights::default();
    queue.roundtrip(&mut lights)?;
    changed(&mut lights);
    wayland_source::attach("screens", connection, queue, lights, changed)?;
    Ok(())
}

/// The screens.
#[derive(Default)]
struct Lights {
    /// When each went dark; None while it's on.
    dark: HashMap<ObjectId, Option<Instant>>,
    /// When those went dark that are on again.
    lit: Vec<Instant>,
}

impl Lights {
    fn set(&mut self, screen: ObjectId, on: bool) {
        let dark = self.dark.entry(screen).or_default();
        if on {
            self.lit.extend(dark.take());
        } else {
            dark.get_or_insert_with(Instant::now);
        }
    }

    /// False without any screen.
    fn all_dark(&self) -> bool {
        !self.dark.is_empty() && self.dark.values().all(Option::is_some)
    }
}

impl Dispatch<ZwlrOutputManagerV1, ()> for Lights {
    fn event(
        _: &mut Self,
        _: &ZwlrOutputManagerV1,
        _: zwlr_output_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }

    event_created_child!(Lights, ZwlrOutputManagerV1, [
        zwlr_output_manager_v1::EVT_HEAD_OPCODE => (ZwlrOutputHeadV1, ()),
    ]);
}

impl Dispatch<ZwlrOutputHeadV1, ()> for Lights {
    fn event(
        lights: &mut Self,
        head: &ZwlrOutputHeadV1,
        event: zwlr_output_head_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_output_head_v1::Event::Enabled { enabled } => lights.set(head.id(), enabled != 0),
            zwlr_output_head_v1::Event::Finished => {
                lights.dark.remove(&head.id());
                if head.version() >= zwlr_output_head_v1::REQ_RELEASE_SINCE {
                    head.release();
                }
            }
            _ => {}
        }
    }

    event_created_child!(Lights, ZwlrOutputHeadV1, [
        zwlr_output_head_v1::EVT_MODE_OPCODE => (ZwlrOutputModeV1, ()),
    ]);
}

impl Dispatch<ZwlrOutputModeV1, ()> for Lights {
    fn event(
        _: &mut Self,
        mode: &ZwlrOutputModeV1,
        event: zwlr_output_mode_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(event, zwlr_output_mode_v1::Event::Finished)
            && mode.version() >= zwlr_output_mode_v1::REQ_RELEASE_SINCE
        {
            mode.release();
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Lights {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

fn set_power(
    globals: &GlobalList,
    handle: &QueueHandle<State>,
    mode: Mode,
) -> Result<(), Box<dyn Error>> {
    let manager: ZwlrOutputPowerManagerV1 = globals.bind(handle, 1..=1, ())?;
    for global in globals.contents().clone_list() {
        if global.interface == "wl_output" {
            let output: WlOutput = globals.registry().bind(global.name, 1, handle, ());
            let power = manager.get_output_power(&output, handle, ());
            power.set_mode(mode);
            // The mode stays, but only one of these can exist per output.
            power.destroy();
        }
    }
    Ok(())
}

#[derive(Default)]
struct State {
    idle: bool,
    input: bool,
}

impl Dispatch<ExtIdleNotificationV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_idle_notification_v1::Event::Idled => state.idle = true,
            ext_idle_notification_v1::Event::Resumed => {
                state.idle = false;
                state.input = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(State: ExtIdleNotifierV1);
delegate_noop!(State: ignore WlOutput);
delegate_noop!(State: ignore WlSeat);
delegate_noop!(State: ZwlrOutputPowerManagerV1);
delegate_noop!(State: ignore ZwlrOutputPowerV1);

#[cfg(test)]
mod tests {
    use super::{Lights, parse};
    use wayland_client::backend::ObjectId;

    #[test]
    fn reads_on_and_off() {
        assert_eq!(parse("screen on"), Some(true));
        assert_eq!(parse("screen off"), Some(false));
        assert_eq!(parse("screen"), None);
        assert_eq!(parse("volume up"), None);
    }

    #[test]
    fn knows_when_it_is_dark() {
        let mut lights = Lights::default();
        assert!(!lights.all_dark());
        lights.set(ObjectId::null(), true);
        assert!(!lights.all_dark() && lights.lit.is_empty());
        lights.set(ObjectId::null(), false);
        assert!(lights.all_dark());
        lights.set(ObjectId::null(), true);
        assert!(!lights.all_dark() && lights.lit.len() == 1);
    }
}
