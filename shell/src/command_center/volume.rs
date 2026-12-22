//! Volume slider for the default output (`audio.rs`). The icon button mutes
//! and unmutes. Hidden when `wpctl` can't be run.

use std::cell::Cell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;

use super::{Latest, Refresh, slider_row};
use crate::audio;

pub fn row() -> (gtk::Box, Refresh) {
    let (row, mute, scale) = slider_row("audio-volume-high-symbolic", "Mute");
    // Set while we move the slider ourselves, so that isn't sent back.
    let updating = Rc::new(Cell::new(false));

    let set_volume = Latest::new(|volume: f64| async move {
        if let Err(err) = audio::set(volume).await {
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
                let state = audio::get().await;
                row.set_visible(state.is_some());
                if let Some((volume, muted)) = state {
                    updating.set(true);
                    scale.set_value(volume);
                    updating.set(false);
                    mute.set_icon_name(audio::icon(volume, muted));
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
                mute.set_icon_name(audio::icon(scale.value(), false));
                set_volume.set(scale.value());
            }
        }
    ));

    let after_mute = Rc::clone(&refresh);
    mute.connect_clicked(move |_| {
        let after_mute = Rc::clone(&after_mute);
        glib::spawn_future_local(async move {
            if let Err(err) = audio::toggle_mute().await {
                eprintln!("lux-shell: volume: {err}");
            }
            after_mute();
        });
    });

    (row, refresh)
}
