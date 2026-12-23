//! Screen brightness slider (`backlight.rs`). Hidden when there's no
//! backlight (e.g. a desktop monitor).

use std::cell::Cell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;

use super::{Latest, Refresh, slider_icon, slider_row};
use crate::backlight::Backlight;

pub fn row() -> (gtk::Box, Refresh) {
    let name = "Brightness";
    let (row, scale) = slider_row(&slider_icon("display-brightness-symbolic", name), name);
    let Some(backlight) = Backlight::find().map(Rc::new) else {
        row.set_visible(false);
        return (row, Rc::new(|| {}));
    };
    let updating = Rc::new(Cell::new(false));

    let set_brightness = Latest::new(glib::clone!(
        #[strong]
        backlight,
        move |fraction: f64| {
            let backlight = Rc::clone(&backlight);
            async move {
                if let Err(err) = backlight.set_fraction(fraction).await {
                    eprintln!("lux-shell: brightness: {err}");
                }
            }
        }
    ));

    let refresh: Refresh = Rc::new(glib::clone!(
        #[weak]
        scale,
        #[strong]
        updating,
        move || {
            if let Some(fraction) = backlight.fraction() {
                updating.set(true);
                scale.set_value(fraction);
                updating.set(false);
            }
        }
    ));

    scale.connect_value_changed(move |scale| {
        if !updating.get() {
            set_brightness.set(scale.value());
        }
    });

    (row, refresh)
}
