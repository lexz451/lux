//! Lux's own pages in the settings app, a patched GNOME Settings. Each page is
//! a subclass of its `CcPanel`; the C side only knows a `…_get_type` function
//! per page, listed in its `cc-panel-loader.c` (settings/patches). The same goes
//! for the group added to its Sound page.

use adw::prelude::*;
use gtk::glib;
use gtk::glib::translate::IntoGlib;

mod autostart;
mod capture;
#[path = "../../../shell/src/capture/config.rs"]
mod capture_config;
mod cc_panel;
mod dock;
#[path = "../../../shell/src/dock/config.rs"]
mod dock_config;
#[path = "../../../shell/src/ini.rs"]
mod ini;
mod lock;
mod lock_config;
mod pro_audio;
mod sound;
mod startup;
mod widgets;

// The pages' types, for the list in `cc-panel-loader.c`.

#[unsafe(no_mangle)]
pub extern "C" fn cc_lux_capture_panel_get_type() -> glib::ffi::GType {
    page_type::<capture::CapturePanel>()
}

#[unsafe(no_mangle)]
pub extern "C" fn cc_lux_lock_panel_get_type() -> glib::ffi::GType {
    page_type::<lock::LockPanel>()
}

#[unsafe(no_mangle)]
pub extern "C" fn cc_lux_startup_panel_get_type() -> glib::ffi::GType {
    page_type::<startup::StartupPanel>()
}

#[unsafe(no_mangle)]
pub extern "C" fn cc_dock_panel_get_type() -> glib::ffi::GType {
    page_type::<dock::DockPanel>()
}

/// Not a page: a group in GNOME's Sound page (`cc-sound-panel.blp`).
#[unsafe(no_mangle)]
pub extern "C" fn cc_lux_sound_group_get_type() -> glib::ffi::GType {
    page_type::<sound::SoundGroup>()
}

fn page_type<T: StaticType>() -> glib::ffi::GType {
    if !gtk::is_initialized() {
        // The C side did it, which gtk-rs can't see. SAFETY: GTK is set up
        // before any page opens, and pages open on its thread.
        unsafe { gtk::set_initialized() };
    }
    T::static_type().into_glib()
}
