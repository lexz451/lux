//! Evolution Data Server's calendars, through its C library `libecal`, which works
//! out the days of events that repeat: exceptions, moved ones, time zones. No
//! crate binds it, so the few functions Lux needs are declared here, and all
//! `unsafe` code of lux-events is in this file. Nothing here creates, changes
//! or removes an event.

use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::ptr;
use std::rc::Rc;

use gtk::glib;
use gtk::glib::translate::{ToGlibPtr, from_glib_full};
use gtk::prelude::*;
use lux_shell::events::{Event, NO_REMINDER};

/// A pointer to one of the libraries' own types.
type Pointer = *mut c_void;
type GError = *mut *mut glib::ffi::GError;
type InstanceCallback =
    unsafe extern "C" fn(Pointer, Pointer, Pointer, Pointer, Pointer, GError) -> c_int;

const EVENTS: c_int = 0; // E_CAL_CLIENT_SOURCE_TYPE_EVENTS
const DONT_WAIT: u32 = u32::MAX; // for an online calendar: what is stored will do
const ONLY_CHANGES: c_int = 0; // E_CAL_CLIENT_VIEW_FLAGS_NONE
const CANCELLED: c_int = 10905; // I_CAL_STATUS_CANCELLED
const ALARM: c_int = 10; // I_CAL_VALARM_COMPONENT
const TRIGGER: c_int = 81; // I_CAL_TRIGGER_PROPERTY

#[link(name = "edataserver-1.2")]
unsafe extern "C" {
    fn e_source_registry_new_sync(cancellable: Pointer, error: GError) -> Pointer;
    fn e_source_registry_list_enabled(
        registry: Pointer,
        extension: *const c_char,
    ) -> *mut glib::ffi::GList;
    fn e_source_get_extension(source: Pointer, name: *const c_char) -> Pointer;
    fn e_source_selectable_get_selected(extension: Pointer) -> c_int;
    fn e_source_get_uid(source: Pointer) -> *const c_char;
}

#[link(name = "ecal-2.0")]
unsafe extern "C" {
    fn e_cal_client_connect_sync(
        source: Pointer,
        kind: c_int,
        wait_seconds: u32,
        cancellable: Pointer,
        error: GError,
    ) -> Pointer;
    fn e_cal_client_set_default_timezone(client: Pointer, zone: Pointer);
    fn e_cal_client_generate_instances_sync(
        client: Pointer,
        start: libc::time_t,
        end: libc::time_t,
        cancellable: Pointer,
        callback: InstanceCallback,
        data: Pointer,
    );
    fn e_cal_client_get_view_sync(
        client: Pointer,
        query: *const c_char,
        view: *mut Pointer,
        cancellable: Pointer,
        error: GError,
    ) -> c_int;
    fn e_cal_client_view_set_flags(view: Pointer, flags: c_int, error: GError);
    fn e_cal_client_view_start(view: Pointer, error: GError);
    fn e_cal_util_get_system_timezone() -> Pointer;
}

#[link(name = "ical-glib")]
unsafe extern "C" {
    fn i_cal_component_get_status(component: Pointer) -> c_int;
    fn i_cal_component_get_summary(component: Pointer) -> *const c_char;
    fn i_cal_component_get_location(component: Pointer) -> *const c_char;
    fn i_cal_component_get_uid(component: Pointer) -> *const c_char;
    fn i_cal_component_get_first_component(component: Pointer, kind: c_int) -> Pointer;
    fn i_cal_component_get_next_component(component: Pointer, kind: c_int) -> Pointer;
    fn i_cal_component_get_first_property(component: Pointer, kind: c_int) -> Pointer;
    fn i_cal_property_get_trigger(property: Pointer) -> Pointer;
    fn i_cal_trigger_get_time(trigger: Pointer) -> Pointer;
    fn i_cal_trigger_get_duration(trigger: Pointer) -> Pointer;
    fn i_cal_duration_as_int(duration: Pointer) -> c_int;
    fn i_cal_time_is_null_time(time: Pointer) -> c_int;
    fn i_cal_time_is_date(time: Pointer) -> c_int;
    fn i_cal_time_get_timezone(time: Pointer) -> Pointer;
    fn i_cal_time_as_timet_with_zone(time: Pointer, zone: Pointer) -> libc::time_t;
    fn i_cal_timezone_get_utc_timezone() -> Pointer;
}

/// A calendar that is open.
struct Calendar {
    client: glib::Object,
    /// Tells of changes for as long as it's kept.
    _view: Option<glib::Object>,
}

/// The connection to Evolution Data Server.
pub struct Calendars {
    registry: glib::Object,
    /// By the ID of their source.
    open: HashMap<String, Calendar>,
    changed: Rc<dyn Fn()>,
    /// The process behind an open calendar ended.
    died: Rc<Cell<bool>>,
}

impl Calendars {
    /// Starts the service that knows the accounts and calendars. `changed` is called
    /// whenever `list` may have another answer.
    pub fn connect(changed: impl Fn() + 'static) -> Result<Calendars, glib::Error> {
        // SAFETY: the new object, or null and an error, is ours.
        let registry: glib::Object = unsafe {
            let mut error = ptr::null_mut();
            let registry = e_source_registry_new_sync(ptr::null_mut(), &mut error);
            owned(registry, error)?
        };
        let changed: Rc<dyn Fn()> = Rc::new(changed);
        for signal in [
            "source-added",
            "source-removed",
            "source-enabled",
            "source-disabled",
            "source-changed",
        ] {
            on(&registry, signal, &changed);
        }
        Ok(Calendars {
            registry,
            open: HashMap::new(),
            changed,
            died: Rc::default(),
        })
    }

    /// The events that touch this span, in all calendars the user has turned on.
    /// Waits for the answers.
    pub fn list(&mut self, from: i64, to: i64) -> Vec<Event> {
        if self.died.take() {
            self.open.clear();
        }
        let sources = self.selected();
        self.open.retain(|id, _| sources.contains_key(id));
        for (id, source) in sources {
            if self.open.contains_key(&id) {
                continue;
            }
            match self.open(&source) {
                Ok(calendar) => {
                    self.open.insert(id, calendar);
                }
                Err(err) => eprintln!("lux-events: a calendar: {err}"),
            }
        }

        let mut events = Vec::new();
        // SAFETY: none of these is null apart from the zones, which may be. The
        // callback gets `events` back, and only during the call.
        unsafe {
            let mut zone = e_cal_util_get_system_timezone();
            if zone.is_null() {
                zone = i_cal_timezone_get_utc_timezone();
            }
            let mut found = Found {
                events: &mut events,
                zone,
            };
            for calendar in self.open.values() {
                let client = pointer(&calendar.client);
                // Else times without a zone, and whole days, would be UTC's.
                e_cal_client_set_default_timezone(client, zone);
                e_cal_client_generate_instances_sync(
                    client,
                    from as libc::time_t,
                    to as libc::time_t,
                    ptr::null_mut(),
                    add,
                    (&raw mut found).cast(),
                );
            }
        }
        events
    }

    /// The calendars that are on, by ID.
    fn selected(&self) -> HashMap<String, glib::Object> {
        const CALENDAR: &CStr = c"Calendar"; // E_SOURCE_EXTENSION_CALENDAR
        let mut selected = HashMap::new();
        // SAFETY: the list and a reference to each source in it are ours. A calendar's
        // extension is an ESourceSelectable, and belongs to its source.
        unsafe {
            let list = e_source_registry_list_enabled(pointer(&self.registry), CALENDAR.as_ptr());
            let mut item = list;
            while !item.is_null() {
                let source: glib::Object = from_glib_full((*item).data.cast());
                let extension = e_source_get_extension(pointer(&source), CALENDAR.as_ptr());
                if e_source_selectable_get_selected(extension) != 0 {
                    selected.insert(text(e_source_get_uid(pointer(&source))), source);
                }
                item = (*item).next;
            }
            glib::ffi::g_list_free(list);
        }
        selected
    }

    fn open(&self, source: &glib::Object) -> Result<Calendar, glib::Error> {
        // SAFETY: the new objects, or null and an error, are ours.
        unsafe {
            let mut error = ptr::null_mut();
            let client = e_cal_client_connect_sync(
                pointer(source),
                EVENTS,
                DONT_WAIT,
                ptr::null_mut(),
                &mut error,
            );
            let client = owned(client, error)?;
            let (died, changed) = (Rc::clone(&self.died), Rc::clone(&self.changed));
            let died: Rc<dyn Fn()> = Rc::new(move || {
                died.set(true);
                changed();
            });
            on(&client, "backend-died", &died);

            // All events, but only what changes from now on.
            let (mut view, mut error) = (ptr::null_mut(), ptr::null_mut());
            let query = c"#t".as_ptr();
            let none = ptr::null_mut();
            e_cal_client_get_view_sync(pointer(&client), query, &mut view, none, &mut error);
            let view = match owned(view, error) {
                Ok(view) => {
                    for signal in ["objects-added", "objects-modified", "objects-removed"] {
                        on(&view, signal, &self.changed);
                    }
                    e_cal_client_view_set_flags(pointer(&view), ONLY_CHANGES, ptr::null_mut());
                    e_cal_client_view_start(pointer(&view), ptr::null_mut());
                    Some(view)
                }
                Err(err) => {
                    eprintln!("lux-events: changes of a calendar: {err}");
                    None
                }
            };
            Ok(Calendar {
                client,
                _view: view,
            })
        }
    }
}

struct Found<'a> {
    events: &'a mut Vec<Event>,
    zone: Pointer,
}

/// Called by libecal for each time an event takes place.
///
/// SAFETY: `component`, `start` and `end` are libecal's and there during the
/// call; `data` is the `Found` that `list` passed.
unsafe extern "C" fn add(
    component: Pointer,
    start: Pointer,
    end: Pointer,
    data: Pointer,
    _cancellable: Pointer,
    _error: GError,
) -> c_int {
    unsafe {
        let found = &mut *data.cast::<Found>();
        // It leaves the ones in that were called off.
        if i_cal_component_get_status(component) != CANCELLED {
            let all_day = i_cal_time_is_date(start) != 0;
            let time = |time: Pointer| {
                let zone = if all_day {
                    i_cal_timezone_get_utc_timezone()
                } else {
                    let own = i_cal_time_get_timezone(time);
                    if own.is_null() { found.zone } else { own }
                };
                i_cal_time_as_timet_with_zone(time, zone) as i64
            };
            let (start, end) = (time(start), time(end));
            found.events.push(Event {
                id: text(i_cal_component_get_uid(component)),
                title: text(i_cal_component_get_summary(component)),
                place: text(i_cal_component_get_location(component)),
                start,
                end: end.max(start),
                all_day,
                reminder: reminder(component),
            });
        }
    }
    // Go on.
    1
}

/// The first reminder before the start, in minutes. One at a fixed time isn't
/// counted.
///
/// SAFETY: `component` is a component. What the functions return is ours.
unsafe fn reminder(component: Pointer) -> i32 {
    let mut earliest = NO_REMINDER;
    unsafe {
        let mut alarm = i_cal_component_get_first_component(component, ALARM);
        while !alarm.is_null() {
            let this: glib::Object = from_glib_full(alarm.cast());
            let property = i_cal_component_get_first_property(alarm, TRIGGER);
            if !property.is_null() {
                let property: glib::Object = from_glib_full(property.cast());
                let trigger: glib::Object =
                    from_glib_full(i_cal_property_get_trigger(pointer(&property)).cast());
                let time: glib::Object =
                    from_glib_full(i_cal_trigger_get_time(pointer(&trigger)).cast());
                if i_cal_time_is_null_time(pointer(&time)) != 0 {
                    let duration: glib::Object =
                        from_glib_full(i_cal_trigger_get_duration(pointer(&trigger)).cast());
                    let seconds = i_cal_duration_as_int(pointer(&duration));
                    if seconds <= 0 {
                        earliest = earliest.max(-(seconds / 60));
                    }
                }
            }
            alarm = i_cal_component_get_next_component(component, ALARM);
            drop(this);
        }
    }
    earliest
}

fn on(object: &glib::Object, signal: &str, call: &Rc<dyn Fn()>) {
    let call = Rc::clone(call);
    object.connect_local(signal, false, move |_| {
        call();
        None
    });
}

/// Lent for a call.
fn pointer(object: &glib::Object) -> Pointer {
    let pointer: *mut glib::gobject_ffi::GObject = object.to_glib_none().0;
    pointer.cast()
}

/// SAFETY: `object` is a new GObject or null, and `error` null or a new error.
unsafe fn owned(
    object: Pointer,
    error: *mut glib::ffi::GError,
) -> Result<glib::Object, glib::Error> {
    unsafe {
        if !error.is_null() {
            return Err(from_glib_full(error));
        }
        if object.is_null() {
            let failed = gtk::gio::IOErrorEnum::Failed;
            return Err(glib::Error::new(failed, "no answer"));
        }
        Ok(from_glib_full(object.cast::<glib::gobject_ffi::GObject>()))
    }
}

/// A copy; empty for null.
///
/// SAFETY: `text` is null or a string that ends with a zero.
unsafe fn text(text: *const c_char) -> String {
    if text.is_null() {
        return String::new();
    }
    let text = unsafe { CStr::from_ptr(text) };
    text.to_string_lossy().trim().to_owned()
}
