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
// The shell's, whole: the pages need only a part.
#[allow(dead_code)]
#[path = "../../../shell/src/frames.rs"]
mod frames;
#[path = "../../../shell/src/ini.rs"]
mod ini;
mod lock;
mod lock_config;
mod pro_audio;
#[path = "../../../shell/src/shortcuts.rs"]
mod shortcuts;
mod shortcuts_page;
mod sound;
mod startup;
#[allow(dead_code)]
#[path = "../../../shell/src/wayfire.rs"]
mod wayfire;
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

/// Not in the list: GNOME's Keyboard page opens it (`cc-keyboard-panel.c`).
#[unsafe(no_mangle)]
pub extern "C" fn cc_lux_shortcuts_page_get_type() -> glib::ffi::GType {
    page_type::<shortcuts_page::ShortcutsPage>()
}

fn page_type<T: StaticType>() -> glib::ffi::GType {
    if !gtk::is_initialized() {
        // The C side did it, which gtk-rs can't see. SAFETY: GTK is set up
        // before any page opens, and pages open on its thread.
        unsafe { gtk::set_initialized() };
    }
    T::static_type().into_glib()
}
