//! The group Lux adds to GNOME's Sound page: sample rate, buffer size, the Pro
//! Audio profile and what is in use. WirePlumber keeps the two choices and hands them to PipeWire
//! (`session/sound/`); hidden where it doesn't know them.

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::OsStr;
use std::time::Duration;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gio, glib};

use crate::pro_audio::Card;

const RATE: &str = "lux.sample-rate";
const BUFFER: &str = "lux.buffer-size";
/// 0 is automatic.
const RATES: &[u32] = &[0, 44100, 48000, 88200, 96000, 176400, 192000];
const BUFFERS: &[u32] = &[0, 32, 64, 128, 256, 512, 1024, 2048];
/// What most sound has, to tell how long a buffer is when the rate is automatic.
const USUAL_RATE: u32 = 48000;

mod imp {
    use super::*;

    struct Rows {
        rate: adw::ComboRow,
        buffer: adw::ComboRow,
        pro: adw::SwitchRow,
        in_use: gtk::Label,
    }

    #[derive(Default)]
    pub struct SoundGroup {
        rows: OnceCell<Rows>,
        /// What the menus list.
        rates: RefCell<Vec<u32>>,
        buffers: RefCell<Vec<u32>>,
        /// The output's, if it has a Pro Audio profile.
        card: RefCell<Option<Card>>,
        /// The output the page shows.
        output: RefCell<String>,
        /// While the menus are filled.
        loading: Cell<bool>,
        /// `pw-top`, while the page is in sight.
        watch: RefCell<Option<gio::Subprocess>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for SoundGroup {
        const NAME: &'static str = "CcLuxSoundGroup";
        type Type = super::SoundGroup;
        type ParentType = adw::PreferencesGroup;
    }

    impl ObjectImpl for SoundGroup {
        fn constructed(&self) {
            self.parent_constructed();
            let group = self.obj();
            group.set_title("Playback and Recording");
            group.set_description(Some(
                "Automatic suits most uses: music plays at its own sample rate if the device \
                 can, and only programs for musicians get a short buffer.",
            ));
            group.set_visible(false);

            let menu = |title: &str, subtitle: &str, key: &'static str| {
                let row = adw::ComboRow::builder()
                    .title(title)
                    .subtitle(subtitle)
                    .build();
                let weak = self.downgrade();
                row.connect_selected_notify(move |row| {
                    if let Some(this) = weak.upgrade()
                        && !this.loading.get()
                    {
                        this.choose(key, row.selected() as usize);
                    }
                });
                group.add(&row);
                row
            };
            let rate = menu("Sample Rate", "", RATE);
            let buffer = menu(
                "Buffer Size",
                "Shorter has less delay, but may crackle",
                BUFFER,
            );
            let pro = adw::SwitchRow::builder()
                .title("Pro Audio")
                .subtitle("Every channel of the output device by itself, for audio interfaces")
                .visible(false)
                .build();
            let weak = self.downgrade();
            pro.connect_active_notify(move |row| {
                if let Some(this) = weak.upgrade()
                    && !this.loading.get()
                {
                    this.switch_pro(row.is_active());
                }
            });
            group.add(&pro);
            let in_use = gtk::Label::builder().css_classes(["dim-label"]).build();
            let row = adw::ActionRow::builder().title("In Use Now").build();
            row.add_suffix(&in_use);
            group.add(&row);
            let _ = self.rows.set(Rows {
                rate,
                buffer,
                pro,
                in_use,
            });
            // Before the group is in sight, which is when `map` comes.
            self.load();
        }
    }

    impl WidgetImpl for SoundGroup {
        fn map(&self) {
            self.parent_map();
            self.load();
            // The profile may have changed too.
            self.output.take();
            self.follow();
        }

        fn unmap(&self) {
            if let Some(process) = self.watch.take() {
                process.force_exit();
            }
            self.parent_unmap();
        }
    }

    impl PreferencesGroupImpl for SoundGroup {}

    impl SoundGroup {
        fn load(&self) {
            let weak = self.downgrade();
            glib::spawn_future_local(async move {
                let rate = setting(&run(&["wpctl", "settings", RATE]).await);
                let buffer = setting(&run(&["wpctl", "settings", BUFFER]).await);
                if let Some(this) = weak.upgrade() {
                    this.obj().set_visible(rate.is_some() && buffer.is_some());
                    if let (Some(rate), Some(buffer)) = (rate, buffer) {
                        this.show(rate, buffer);
                    }
                }
            });
        }

        fn show(&self, rate: u32, buffer: u32) {
            let Some(rows) = self.rows.get() else {
                return;
            };
            self.loading.set(true);
            *self.rates.borrow_mut() = with(RATES, rate);
            *self.buffers.borrow_mut() = with(BUFFERS, buffer);
            let real_rate = if rate == 0 { USUAL_RATE } else { rate };
            fill(&rows.rate, &self.rates.borrow(), rate, kilohertz);
            fill(&rows.buffer, &self.buffers.borrow(), buffer, |samples| {
                duration(samples, real_rate)
            });
            self.loading.set(false);
        }

        fn choose(&self, key: &'static str, at: usize) {
            let values = if key == RATE {
                &self.rates
            } else {
                &self.buffers
            };
            let Some(value) = values.borrow().get(at).copied() else {
                return;
            };
            let weak = self.downgrade();
            glib::spawn_future_local(async move {
                run(&["wpctl", "settings", "--save", key, &value.to_string()]).await;
                // Show what holds: it may not have worked, and the rate changes
                // how long the buffers are.
                if let Some(this) = weak.upgrade() {
                    this.load();
                }
            });
        }

        async fn load_card(&self) {
            let card = Card::current(&run(&["pw-dump"]).await);
            if let Some(rows) = self.rows.get() {
                self.loading.set(true);
                rows.pro.set_visible(card.is_some());
                rows.pro
                    .set_active(card.as_ref().is_some_and(|card| card.on));
                self.loading.set(false);
            }
            self.card.replace(card);
        }

        fn switch_pro(&self, on: bool) {
            let Some(card) = self.card.take() else {
                return;
            };
            let weak = self.downgrade();
            glib::spawn_future_local(async move {
                let was_input = card.is_input(&run(&["pw-dump"]).await);
                let command = card.switch(on);
                run(&command.each_ref().map(String::as_str)).await;
                // Its new outputs and inputs take a moment.
                glib::timeout_future(Duration::from_millis(500)).await;
                let dump = run(&["pw-dump"]).await;
                let output = card.first(&dump, "Audio/Sink");
                let input = card.first(&dump, "Audio/Source").filter(|_| was_input);
                for node in output.into_iter().chain(input) {
                    run(&["wpctl", "set-default", &node.to_string()]).await;
                }
                if let Some(this) = weak.upgrade() {
                    this.load_card().await;
                }
            });
        }

        /// Keep "In Use Now" up to date with `pw-top`, which prints every second.
        fn follow(&self) {
            let argv = ["pw-top", "--batch-mode"].map(OsStr::new);
            let Ok(process) = gio::Subprocess::newv(&argv, gio::SubprocessFlags::STDOUT_PIPE)
            else {
                return;
            };
            let Some(output) = process.stdout_pipe() else {
                return;
            };
            // Reaped when it exits.
            process.wait_async(None::<&gio::Cancellable>, |_| {});
            if let Some(old) = self.watch.replace(Some(process)) {
                old.force_exit();
            }
            let lines = gio::DataInputStream::new(&output);
            let weak = self.downgrade();
            glib::spawn_future_local(async move {
                let mut table = String::new();
                while let Ok(Some(line)) = lines.read_line_utf8_future(glib::Priority::LOW).await {
                    // A heading starts each table.
                    if !line.starts_with("S ") || !line.contains("QUANT") {
                        table.push_str(&line);
                        table.push('\n');
                        continue;
                    }
                    let sink = run(&["wpctl", "inspect", "@DEFAULT_AUDIO_SINK@"]).await;
                    let sink = node_name(&sink).unwrap_or_default();
                    let used = in_use(&table, sink);
                    table.clear();
                    let Some(this) = weak.upgrade() else {
                        break;
                    };
                    if let Some(rows) = this.rows.get() {
                        rows.in_use
                            .set_label(used.as_deref().unwrap_or("Nothing is playing"));
                    }
                    if *this.output.borrow() != sink {
                        this.output.replace(sink.to_owned());
                        this.load_card().await;
                    }
                }
            });
        }
    }
}

fn fill(row: &adw::ComboRow, values: &[u32], chosen: u32, name: impl Fn(u32) -> String) {
    let names: Vec<String> = values
        .iter()
        .map(|value| match value {
            0 => "Automatic".into(),
            _ => name(*value),
        })
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    row.set_model(Some(&gtk::StringList::new(&names)));
    let at = values.iter().position(|value| *value == chosen);
    row.set_selected(at.unwrap_or(0) as u32);
}

/// The values, and one of the user's own, set with `wpctl`.
fn with(values: &[u32], own: u32) -> Vec<u32> {
    let mut values = values.to_vec();
    if let Err(at) = values.binary_search(&own) {
        values.insert(at, own);
    }
    values
}

/// A command's output, empty if it can't be run.
async fn run(argv: &[&str]) -> String {
    let argv: Vec<&OsStr> = argv.iter().map(OsStr::new).collect();
    let flags = gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_SILENCE;
    let Ok(process) = gio::Subprocess::newv(&argv, flags) else {
        return String::new();
    };
    let output = process.communicate_utf8_future(None).await;
    output
        .ok()
        .and_then(|(text, _)| text)
        .map(Into::into)
        .unwrap_or_default()
}

/// From "Value: 128 (Saved: 128)".
fn setting(output: &str) -> Option<u32> {
    let value = output.trim().strip_prefix("Value:")?;
    value.split_whitespace().next()?.parse().ok()
}

/// From what `wpctl inspect` prints: `  * node.name = "alsa_output…"`.
fn node_name(output: &str) -> Option<&str> {
    let line = output.lines().find(|line| line.contains("node.name = "))?;
    line.split('"').nth(1)
}

/// What the output runs at, from one table of `pw-top`: a line per device that
/// sets the pace, followed by those that follow it, marked with = or +. None if
/// it isn't running.
fn in_use(table: &str, sink: &str) -> Option<String> {
    let mut pace = None;
    for line in table.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let &[state, _, samples, rate, ..] = words.as_slice() else {
            continue;
        };
        if !words.contains(&"=") && !words.contains(&"+") {
            pace = Some((samples.parse::<u32>().ok()?, rate.parse::<u32>().ok()?));
        }
        if words.last() != Some(&sink) {
            continue;
        }
        let (samples, rate) = pace.filter(|(samples, rate)| *samples > 0 && *rate > 0)?;
        if state != "R" {
            return None;
        }
        // The device's own, after its format and channels: "S32P 2 96000".
        let own = words
            .iter()
            .rev()
            .skip(1)
            .find_map(|word| word.parse::<u32>().ok())
            .filter(|own| *own >= 8000 && *own != rate);
        let rate_text = match own {
            Some(own) => format!("{}, converted from {}", kilohertz(own), kilohertz(rate)),
            None => kilohertz(rate),
        };
        return Some(format!("{rate_text} · {}", duration(samples, rate)));
    }
    None
}

/// "44.1 kHz".
fn kilohertz(rate: u32) -> String {
    format!("{} kHz", f64::from(rate) / 1000.0)
}

/// "128 samples (2.7 ms)".
fn duration(samples: u32, rate: u32) -> String {
    let ms = f64::from(samples) * 1000.0 / f64::from(rate);
    format!("{samples} samples ({ms:.1} ms)")
}

glib::wrapper! {
    pub struct SoundGroup(ObjectSubclass<imp::SoundGroup>)
        @extends adw::PreferencesGroup, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_wpctl() {
        assert_eq!(setting("Value: 128 (Saved: 128)\n"), Some(128));
        assert_eq!(setting("Value: 0\n"), Some(0));
        assert_eq!(setting("Setting 'lux.buffer-size' not found\n"), None);
        assert_eq!(setting(""), None);
        let inspect = "id 63, type PipeWire:Interface:Node\n    media.class = \"Audio/Sink\"\n  * node.name = \"alsa_output.a\"\n";
        assert_eq!(node_name(inspect), Some("alsa_output.a"));
    }

    #[test]
    fn a_value_of_the_users_own_joins_the_menu() {
        assert_eq!(with(&[0, 64, 128], 128), [0, 64, 128]);
        assert_eq!(with(&[0, 64, 128], 96), [0, 64, 96, 128]);
        assert_eq!(with(&[0, 64, 128], 4096), [0, 64, 128, 4096]);
    }

    #[test]
    fn names() {
        assert_eq!(kilohertz(44100), "44.1 kHz");
        assert_eq!(kilohertz(96000), "96 kHz");
        assert_eq!(duration(256, 48000), "256 samples (5.3 ms)");
        assert_eq!(duration(256, 96000), "256 samples (2.7 ms)");
    }

    const TABLE: &str = "\
S   29      0      0    ---     ---   ---   ---     0                  Dummy-Driver
R  136    128  96000   5.9us   4.7us  0.00  0.00    0     S32P 2 96000 alsa_output.a
R  151   9600  96000  17.2us   3.0us  0.01  0.00    0    S32LE 2 96000  = pw-play
R   70    256  44100   5.9us   4.7us  0.00  0.00    0     S32P 2 44100 alsa_input.b
R   71      0      0   5.9us   4.7us  0.00  0.00    0     S32P 2 48000  = alsa_output.b
S   39      0      0    ---     ---   ---   ---     0                  alsa_output.c
";

    #[test]
    fn reads_what_the_output_runs_at() {
        let used = |sink| in_use(TABLE, sink);
        assert_eq!(
            used("alsa_output.a").as_deref(),
            Some("96 kHz · 128 samples (1.3 ms)")
        );
        // An input sets the pace, and the device has a rate of its own.
        assert_eq!(
            used("alsa_output.b").as_deref(),
            Some("48 kHz, converted from 44.1 kHz · 256 samples (5.8 ms)")
        );
        assert_eq!(used("alsa_output.c"), None);
        assert_eq!(used("alsa_output"), None);
    }
}
