//! Volume slider for the default output (`audio.rs`). The icon button mutes
//! and unmutes. Hidden when `wpctl` can't be run. When sound has more than one
//! place to go, an arrow opens the list of outputs under it. While the command
//! center is open both follow changes made elsewhere.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::glib;
use gtk::prelude::*;

use super::{Details, Latest, Refresh, Row, clear, details_list, radio, slider_row};
use crate::audio;
use crate::audio::outputs::{self, Output, Watch};

const PAGE: &str = "sound";
/// How long the slider is left alone after it was moved: until then, what
/// PipeWire reports may be a step behind.
const SETTLE: Duration = Duration::from_millis(600);

/// The row, what reads its state, and what starts and stops following changes.
pub fn row(details: &Rc<Details>) -> (gtk::Box, Refresh, impl Fn(bool) + use<>) {
    let (row, mute, scale) = slider_row("audio-volume-high-symbolic", "Mute");
    // Set while we move the slider ourselves, so that isn't sent back.
    let updating = Rc::new(Cell::new(false));

    let moved: Rc<Cell<Option<Instant>>> = Rc::default();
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
        #[strong]
        moved,
        move |scale| {
            if !updating.get() {
                moved.set(Some(Instant::now()));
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

    let show_outputs = outputs_list(&row, details);
    let read_volume = Rc::clone(&refresh);
    let changed: Rc<dyn Fn(Vec<Output>)> = Rc::new(move |outputs| {
        show_outputs(outputs);
        if moved.get().is_none_or(|at| at.elapsed() > SETTLE) {
            read_volume();
        }
    });
    let watching: RefCell<Option<Watch>> = RefCell::default();
    let watch = move |on: bool| {
        watching.replace(on.then(|| Watch::new(Rc::clone(&changed))).flatten());
    };
    (row, refresh, watch)
}

/// The arrow at the end of the row and the page it opens, and what updates
/// both.
fn outputs_list(row: &gtk::Box, details: &Rc<Details>) -> impl Fn(Vec<Output>) + use<> {
    let arrow = gtk::Button::from_icon_name("pan-end-symbolic");
    arrow.add_css_class("flat");
    arrow.add_css_class("circular");
    let label = "Sound Output";
    arrow.set_tooltip_text(Some(label));
    arrow.update_property(&[gtk::accessible::Property::Label(label)]);
    arrow.set_visible(false);
    row.append(&arrow);
    arrow.connect_clicked(glib::clone!(
        #[weak]
        details,
        move |_| details.toggle(PAGE)
    ));

    let (scroll, list) = details_list();
    // Always up to date while the command center is open.
    details.add(PAGE, label, &scroll, Rc::new(|| {}));
    let details = Rc::downgrade(details);
    let shown: RefCell<Vec<Output>> = RefCell::default();
    move |outputs| {
        arrow.set_visible(outputs.len() > 1);
        if outputs.len() < 2
            && let Some(details) = details.upgrade()
            && details.is_open(PAGE)
        {
            details.close();
        }
        // Rows stay as they are, with the focus and the pointer on them,
        // unless something is different.
        if *shown.borrow() != outputs {
            fill(&list, &outputs);
            shown.replace(outputs);
        }
    }
}

fn fill(list: &gtk::Box, outputs: &[Output]) {
    let focused = list.focus_child().is_some();
    clear(list);
    for output in outputs {
        let row = Row::new(output.icon, &output.name);
        row.set_subtitle(&output.device);
        row.set_end_icon(radio(output.current));
        let chosen = output.clone();
        // PipeWire then reports the change, which updates the list.
        row.button.connect_clicked(move |_| {
            let chosen = chosen.clone();
            glib::spawn_future_local(async move {
                if let Err(err) = outputs::choose(&chosen).await {
                    eprintln!("lux-shell: sound output: {err}");
                }
            });
        });
        list.append(&row.button);
        if focused && output.current {
            row.button.grab_focus();
        }
    }
}
