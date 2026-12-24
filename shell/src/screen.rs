//! `lux-shell screen on` and `screen off`: the power of every screen, through
//! wlr-output-power-management. session/lux-lock turns a locked screen off
//! with it after a while. `screen off` stays until the next input and turns
//! them on again: swayidle would forget to, if something starts holding off
//! idle while they are dark. The login screen, which has no swayidle, turns
//! them off itself (`rest`).

use std::error::Error;
use std::time::Duration;

use wayland_client::globals::{GlobalList, GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::{wl_output::WlOutput, wl_registry};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{self, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};
use wayland_protocols_wlr::output_power_management::v1::client::{
    zwlr_output_power_manager_v1::ZwlrOutputPowerManagerV1,
    zwlr_output_power_v1::{Mode, ZwlrOutputPowerV1},
};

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
    use super::parse;

    #[test]
    fn reads_on_and_off() {
        assert_eq!(parse("screen on"), Some(true));
        assert_eq!(parse("screen off"), Some(false));
        assert_eq!(parse("screen"), None);
        assert_eq!(parse("volume up"), None);
    }
}
