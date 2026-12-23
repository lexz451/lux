//! The thumbnail of what was just captured, in the bottom right corner for a
//! few seconds. A click opens it, and it can be dragged into an app. Under
//! the pointer it stays.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, gdk_pixbuf, gio, glib, graphene};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

/// The largest it gets, in logical pixels.
const WIDTH: i32 = 220;
const HEIGHT: i32 = 160;
/// The smallest, for a thin area: room for the close button.
const SMALLEST: i32 = 44;

pub struct Thumbnail {
    window: gtk::Window,
    timer: RefCell<Option<glib::SourceId>>,
    stay: Duration,
    /// The pointer is on it, or it's being dragged.
    held: Cell<bool>,
    dragged: Cell<bool>,
}

/// What it shows, and which file it stands for.
pub struct Item<'a> {
    pub picture: &'a Path,
    pub file: &'a Path,
    pub video: bool,
}

impl Thumbnail {
    pub fn show(
        app: &adw::Application,
        item: &Item,
        stay: Duration,
        clicked: impl Fn() + 'static,
    ) -> Result<Rc<Thumbnail>, glib::Error> {
        // Twice the size, for scaled screens.
        let pixbuf =
            gdk_pixbuf::Pixbuf::from_file_at_scale(item.picture, 2 * WIDTH, 2 * HEIGHT, true)?;
        // GTK would rather load the file itself, but can't scale it.
        #[allow(deprecated)]
        let texture = gdk::Texture::for_pixbuf(&pixbuf);
        let size = (pixbuf.width() as f32 / 2.0, pixbuf.height() as f32 / 2.0);
        let size = graphene::Size::new(size.0, size.1);
        let half = gtk::Snapshot::new();
        half.append_texture(
            &texture,
            &graphene::Rect::new(0.0, 0.0, size.width(), size.height()),
        );
        let paintable = half.to_paintable(Some(&size));
        let picture = gtk::Picture::new();
        picture.set_paintable(paintable.as_ref());
        picture.set_content_fit(gtk::ContentFit::Contain);
        picture.set_size_request(SMALLEST, SMALLEST);
        picture.set_overflow(gtk::Overflow::Hidden);
        let what = if item.video {
            "Recording saved. Click to open it"
        } else {
            "Screenshot saved and copied. Click to edit it"
        };
        picture.set_alternative_text(Some(what));

        let card = gtk::Overlay::new();
        card.add_css_class("lux-surface");
        card.add_css_class("lux-thumbnail-card");
        card.set_child(Some(&picture));
        card.set_tooltip_text(Some(what));
        card.set_cursor_from_name(Some("pointer"));
        if item.video {
            let play = gtk::Image::from_icon_name("media-playback-start-symbolic");
            play.add_css_class("play");
            play.set_halign(gtk::Align::Center);
            play.set_valign(gtk::Align::Center);
            card.add_overlay(&play);
        }
        let close = gtk::Button::from_icon_name("window-close-symbolic");
        for class in ["close", "osd"] {
            close.add_css_class(class);
        }
        close.set_halign(gtk::Align::End);
        close.set_valign(gtk::Align::Start);
        close.set_tooltip_text(Some("Close"));
        close.set_visible(false);
        card.add_overlay(&close);

        let window = gtk::Window::new();
        window.set_application(Some(app));
        window.set_title(Some("Capture"));
        window.init_layer_shell();
        window.set_namespace(Some("lux-thumbnail"));
        window.add_css_class("lux-thumbnail");
        window.set_layer(Layer::Overlay);
        window.set_keyboard_mode(KeyboardMode::None);
        // Clear of the panel and the dock, which reserve their space.
        window.set_anchor(Edge::Bottom, true);
        window.set_anchor(Edge::Right, true);
        window.set_resizable(false);
        window.set_child(Some(&card));

        let this = Rc::new(Thumbnail {
            window,
            timer: RefCell::default(),
            stay,
            held: Cell::new(false),
            dragged: Cell::new(false),
        });
        let weak = Rc::downgrade(&this);
        close.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.close();
            }
        });

        let pointer = gtk::EventControllerMotion::new();
        let weak = Rc::downgrade(&this);
        pointer.connect_contains_pointer_notify(move |pointer| {
            let inside = pointer.contains_pointer();
            close.set_visible(inside);
            if let Some(this) = weak.upgrade() {
                this.held.set(inside);
                this.wait();
            }
        });
        card.add_controller(pointer);

        let click = gtk::GestureClick::new();
        let weak = Rc::downgrade(&this);
        click.connect_released(move |_, _, _, _| {
            if let Some(this) = weak.upgrade() {
                this.close();
                clicked();
            }
        });
        card.add_controller(click);
        this.drag(&card, item.file, paintable.as_ref());

        this.window.present();
        this.wait();
        Ok(this)
    }

    pub fn close(&self) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        self.window.destroy();
    }

    /// Go after a while, counted again from now.
    fn wait(self: &Rc<Self>) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        if self.held.get() || self.dragged.get() {
            return;
        }
        let this = Rc::clone(self);
        let timer = glib::timeout_add_local_once(self.stay, move || {
            this.timer.take();
            this.window.destroy();
        });
        self.timer.replace(Some(timer));
    }

    /// Dragged into an app, it's the file.
    fn drag(self: &Rc<Self>, card: &gtk::Overlay, file: &Path, icon: Option<&gdk::Paintable>) {
        let files = gdk::FileList::from_array(&[gio::File::for_path(file)]);
        let source = gtk::DragSource::new();
        source.set_actions(gdk::DragAction::COPY);
        source.set_content(Some(&gdk::ContentProvider::for_value(&files.to_value())));
        source.set_icon(icon, 0, 0);
        let weak = Rc::downgrade(self);
        source.connect_drag_begin(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.dragged.set(true);
                this.wait();
            }
        });
        let weak = Rc::downgrade(self);
        source.connect_drag_end(move |_, _, _| {
            if let Some(this) = weak.upgrade() {
                this.dragged.set(false);
                this.wait();
            }
        });
        card.add_controller(source);
    }
}
