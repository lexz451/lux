//! The panel's first and last buttons, which reach the screen's corners. GTK doesn't
//! count a click in a button's round corner. These take one anywhere in their
//! rectangle, so that the pointer can be thrown into the corner.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

macro_rules! corner_button {
    ($name:ident, $module:ident, $gtype:literal, $parent:ty, $parent_impl:ident $(, $also:ty)*) => {
        mod $module {
            use super::*;

            #[derive(Default)]
            pub struct $name;

            #[glib::object_subclass]
            impl ObjectSubclass for $name {
                const NAME: &'static str = $gtype;
                type Type = super::$name;
                type ParentType = $parent;
            }

            impl ObjectImpl for $name {}
            impl WidgetImpl for $name {
                fn contains(&self, x: f64, y: f64) -> bool {
                    let bounds = self.obj().compute_bounds(&*self.obj());
                    // From the padding's corner: the border is at negative places.
                    bounds.is_some_and(|bounds| {
                        let inside = |at: f64, from: f32, size: f32| {
                            at >= f64::from(from) && at < f64::from(from + size)
                        };
                        inside(x, bounds.x(), bounds.width()) && inside(y, bounds.y(), bounds.height())
                    })
                }
            }
            impl ButtonImpl for $name {}
            corner_button!(@toggle $parent_impl $name);
        }

        glib::wrapper! {
            pub struct $name(ObjectSubclass<$module::$name>)
                @extends $($also,)* gtk::Button, gtk::Widget,
                @implements gtk::Accessible, gtk::Actionable, gtk::Buildable, gtk::ConstraintTarget;
        }

        impl Default for $name {
            fn default() -> Self {
                glib::Object::new()
            }
        }
    };
    (@toggle ToggleButtonImpl $name:ident) => {
        impl ToggleButtonImpl for $name {}
    };
    (@toggle ButtonImpl $name:ident) => {};
}

corner_button!(
    CornerButton,
    button,
    "LuxCornerButton",
    gtk::Button,
    ButtonImpl
);
corner_button!(
    CornerToggle,
    toggle,
    "LuxCornerToggle",
    gtk::ToggleButton,
    ToggleButtonImpl,
    gtk::ToggleButton
);
