//! Volume slider for the default output, through WirePlumber's `wpctl`.
//! The icon button mutes and unmutes. Hidden when `wpctl` can't be run.

use std::cell::Cell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;

use super::{Latest, Refresh, run, slider_row};

const SINK: &str = "@DEFAULT_AUDIO_SINK@";

pub fn row() -> (gtk::Box, Refresh) {
    let (row, mute, scale) = slider_row("audio-volume-high-symbolic", "Mute");
    // Set while we move the slider ourselves, so that isn't sent back.
    let updating = Rc::new(Cell::new(false));

    let set_volume = Latest::new(|volume: f64| async move {
        let volume = format!("{volume:.2}");
        // -l 1.0: no boost past 100% from the slider.
        if let Err(err) = run(&["wpctl", "set-volume", "-l", "1.0", SINK, &volume]).await {
            eprintln!("lux-shell: volume: {err}");
        }
    });

    let refresh: Refresh = Rc::new(glib::clone!(
        #[weak]
        row,
        #[weak]
        mute,
        #[weak]
        scale,
        #[strong]
        updating,
        move || {
            let (row, mute, scale, updating) = (
                row.clone(),
                mute.clone(),
                scale.clone(),
                Rc::clone(&updating),
            );
            glib::spawn_future_local(async move {
                let state = run(&["wpctl", "get-volume", SINK])
                    .await
                    .ok()
                    .and_then(|out| parse(&out));
                row.set_visible(state.is_some());
                if let Some((volume, muted)) = state {
                    updating.set(true);
                    scale.set_value(volume);
                    updating.set(false);
                    mute.set_icon_name(icon(volume, muted));
                }
            });
        }
    ));

    scale.connect_value_changed(glib::clone!(
        #[weak]
        mute,
        #[strong]
        updating,
        move |scale| {
            if !updating.get() {
                mute.set_icon_name(icon(scale.value(), false));
                set_volume.set(scale.value());
            }
        }
    ));

    let after_mute = Rc::clone(&refresh);
    mute.connect_clicked(move |_| {
        let after_mute = Rc::clone(&after_mute);
        glib::spawn_future_local(async move {
            if let Err(err) = run(&["wpctl", "set-mute", SINK, "toggle"]).await {
                eprintln!("lux-shell: volume: {err}");
            }
            after_mute();
        });
    });

    (row, refresh)
}

/// `wpctl get-volume` prints e.g. "Volume: 0.40" or "Volume: 0.40 [MUTED]".
fn parse(output: &str) -> Option<(f64, bool)> {
    let rest = output.trim().strip_prefix("Volume:")?.trim();
    let volume = rest.split_whitespace().next()?.parse().ok()?;
    Some((volume, rest.contains("[MUTED]")))
}

fn icon(volume: f64, muted: bool) -> &'static str {
    if muted || volume <= 0.0 {
        "audio-volume-muted-symbolic"
    } else if volume < 0.34 {
        "audio-volume-low-symbolic"
    } else if volume < 0.67 {
        "audio-volume-medium-symbolic"
    } else {
        "audio-volume-high-symbolic"
    }
}

#[cfg(test)]
mod tests {
    use super::{icon, parse};

    #[test]
    fn parses_wpctl_output() {
        assert_eq!(parse("Volume: 0.40\n"), Some((0.40, false)));
        assert_eq!(parse("Volume: 0.00 [MUTED]\n"), Some((0.0, true)));
        assert_eq!(parse("error"), None);
    }

    #[test]
    fn icon_follows_level_and_mute() {
        assert_eq!(icon(0.5, true), "audio-volume-muted-symbolic");
        assert_eq!(icon(0.0, false), "audio-volume-muted-symbolic");
        assert_eq!(icon(0.2, false), "audio-volume-low-symbolic");
        assert_eq!(icon(0.5, false), "audio-volume-medium-symbolic");
        assert_eq!(icon(0.9, false), "audio-volume-high-symbolic");
    }
}
