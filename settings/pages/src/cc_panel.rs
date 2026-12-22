//! `CcPanel`, the C class every page in GNOME Settings derives from
//! (`shell/cc-panel.h`): what gtk-rs needs to derive from it too. If a release
//! makes either struct larger, GLib refuses to register the page's type and
//! says so.

use adw::subclass::prelude::*;
use gtk::glib;

pub mod ffi {
    use std::ffi::c_char;

    #[repr(C)]
    pub struct CcPanel {
        pub parent_instance: adw::ffi::AdwNavigationPage,
    }

    #[repr(C)]
    pub struct CcPanelClass {
        pub parent_class: adw::ffi::AdwNavigationPageClass,
        pub get_help_uri: Option<unsafe extern "C" fn(*mut CcPanel) -> *const c_char>,
    }

    unsafe extern "C" {
        pub fn cc_panel_get_type() -> gtk::glib::ffi::GType;
    }
}

glib::wrapper! {
    pub struct CcPanel(Object<ffi::CcPanel, ffi::CcPanelClass>)
        @extends adw::NavigationPage, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;

    match fn {
        type_ => || ffi::cc_panel_get_type(),
    }
}

unsafe impl<T: NavigationPageImpl> IsSubclassable<T> for CcPanel {}
