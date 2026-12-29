//! Turning the wheel on what's playing: the player's own volume, as in KDE. Some have
//! none, and browsers have one that they don't change: then it's the computer's.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;

use super::Player;
use crate::{audio, dbus, osd};

pub struct Volume {
    app: glib::WeakRef<adw::Application>,
    /// Turns not answered yet. One change at a time, so that each begins at the
    /// level the last one set.
    turns: Rc<Cell<i32>>,
    /// The player they are for.
    player: Rc<RefCell<Option<Rc<Player>>>>,
    busy: Rc<Cell<bool>>,
}

impl Volume {
    pub fn new(app: &adw::Application) -> Volume {
        Volume {
            app: app.downgrade(),
            turns: Rc::default(),
            player: Rc::default(),
            busy: Rc::default(),
        }
    }

    pub fn step(&self, player: Option<Rc<Player>>, steps: i32) {
        self.player.replace(player);
        self.turns.set(self.turns.get() + steps);
        if self.busy.replace(true) {
            return;
        }
        let (turns, busy) = (Rc::clone(&self.turns), Rc::clone(&self.busy));
        let (player, app) = (Rc::clone(&self.player), self.app.clone());
        glib::spawn_future_local(async move {
            while turns.get() != 0 {
                let steps = turns.take();
                let player = player.borrow().clone();
                let level = match player {
                    Some(player) if player.volume.get() != Some(false) => player.step(steps).await,
                    _ => None,
                };
                match (level, app.upgrade()) {
                    (Some(level), _) => osd::show("audio-x-generic-symbolic", level),
                    (None, Some(app)) => {
                        let key = if steps > 0 {
                            "volume up"
                        } else {
                            "volume down"
                        };
                        for _ in 0..steps.abs() {
                            app.activate_action("media-key", Some(&key.to_variant()));
                        }
                    }
                    _ => {}
                }
            }
            busy.set(false);
        });
    }
}

impl Player {
    /// The new level, or None if it has none that can be changed.
    async fn step(&self, steps: i32) -> Option<f64> {
        let now = self.level().await?;
        let wanted = stepped(now, steps);
        if wanted == now {
            return Some(now);
        }
        let result = dbus::set_property(&self.proxy, "Volume", wanted.to_variant()).await;
        if result.is_ok() && self.volume.get().is_none() {
            // Not every player is done when it answers.
            glib::timeout_future(Duration::from_millis(100)).await;
            let after = self.level().await;
            self.volume
                .set(Some(after.is_some_and(|after| after != now)));
        } else if result.is_err() {
            self.volume.set(Some(false));
        }
        (self.volume.get() == Some(true)).then_some(wanted)
    }

    async fn level(&self) -> Option<f64> {
        let level = self.read("Volume").await?.get::<f64>();
        level.filter(|level| level.is_finite())
    }
}

/// Never past 100%, but one that is louder already isn't made quieter by going up.
fn stepped(volume: f64, steps: i32) -> f64 {
    if volume > 1.0 && steps > 0 {
        return volume;
    }
    audio::stepped(volume, f64::from(steps) * audio::STEP)
}

#[cfg(test)]
mod tests {
    use super::stepped;

    #[test]
    fn whole_steps() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert!(close(stepped(0.5, 1), 0.55) && close(stepped(0.52, -2), 0.4));
        assert!(close(stepped(0.98, 3), 1.0) && close(stepped(0.02, -1), 0.0));
        assert!(close(stepped(1.3, 1), 1.3) && close(stepped(1.3, -1), 1.0));
    }
}
