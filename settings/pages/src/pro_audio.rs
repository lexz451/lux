//! The Pro Audio profile of the card sound goes to: every channel as it is, for
//! interfaces with many of them. GNOME's Configuration row can't offer it: it
//! lists the profiles of a port, and this one has no ports.

use serde_json::Value;

#[derive(Debug, PartialEq)]
pub struct Card {
    id: u64,
    /// Whether Pro Audio is in use.
    pub on: bool,
    pro: u64,
    /// The best of the others.
    usual: u64,
}

impl Card {
    /// Of the current output, from what `pw-dump` prints. None if it has no such
    /// profile, or is the computer's own, where it's of no use.
    pub fn current(dump: &str) -> Option<Card> {
        let objects: Vec<Value> = serde_json::from_str(dump).ok()?;
        let output = default_node(&objects, "default.audio.sink")?;
        let id = card_of(output)?;
        let info = &objects.iter().find(|object| object["id"] == id)?["info"];
        let driver = info["props"]["alsa.driver_name"].as_str()?;
        if ["snd_hda", "snd_sof", "snd_soc"]
            .iter()
            .any(|own| driver.starts_with(own))
        {
            return None;
        }
        let profiles = info["params"]["EnumProfile"].as_array()?;
        let pro = profiles
            .iter()
            .find(|profile| profile["name"] == "pro-audio")?;
        let usual = profiles
            .iter()
            .filter(|profile| {
                profile["name"] != "pro-audio"
                    && profile["name"] != "off"
                    && profile["available"] != "no"
            })
            .max_by_key(|profile| profile["priority"].as_u64())?;
        Some(Card {
            id,
            on: info["params"]["Profile"][0]["name"] == "pro-audio",
            pro: pro["index"].as_u64()?,
            usual: usual["index"].as_u64()?,
        })
    }

    /// The command that turns it on or off. The card is kept with it.
    pub fn switch(&self, on: bool) -> [String; 4] {
        let index = if on { self.pro } else { self.usual };
        [
            "wpctl".into(),
            "set-profile".into(),
            self.id.to_string(),
            index.to_string(),
        ]
    }

    /// Whether the default input is this card's, from what `pw-dump` prints.
    pub fn is_input(&self, dump: &str) -> bool {
        let objects: Vec<Value> = serde_json::from_str(dump).unwrap_or_default();
        default_node(&objects, "default.audio.source").and_then(card_of) == Some(self.id)
    }

    /// The card's first output or input, by the names of the new profile: the
    /// old ones are gone, and sound would go to another card.
    pub fn first(&self, dump: &str, class: &str) -> Option<u64> {
        let objects: Vec<Value> = serde_json::from_str(dump).ok()?;
        objects
            .iter()
            .filter(|object| {
                object["info"]["props"]["media.class"] == class && card_of(object) == Some(self.id)
            })
            .min_by_key(|object| object["info"]["props"]["node.name"].as_str())?["id"]
            .as_u64()
    }
}

fn default_node<'a>(objects: &'a [Value], key: &str) -> Option<&'a Value> {
    let name = objects
        .iter()
        .filter(|object| object["props"]["metadata.name"] == "default")
        .flat_map(|object| object["metadata"].as_array().into_iter().flatten())
        .find(|entry| entry["key"] == key)?["value"]["name"]
        .as_str()?;
    objects
        .iter()
        .find(|object| object["info"]["props"]["node.name"] == name)
}

/// The ID is a number, or a number in a string.
fn card_of(node: &Value) -> Option<u64> {
    let id = &node["info"]["props"]["device.id"];
    id.as_u64().or_else(|| id.as_str()?.parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dump(driver: &str, profile: &str) -> String {
        let node = |id: u32, name: &str, class: &str, card: Value| {
            json!({ "id": id, "info": { "props": {
                "node.name": name, "media.class": class, "device.id": card } } })
        };
        json!([
            { "id": 9, "props": { "metadata.name": "default" }, "metadata": [
                { "key": "default.audio.sink", "value": { "name": "usb-out-0" } },
                { "key": "default.audio.source", "value": { "name": "camera" } },
            ] },
            node(20, "usb-out-1", "Audio/Sink", json!(40)),
            node(21, "usb-out-0", "Audio/Sink", json!("40")),
            node(22, "usb-in-0", "Audio/Source", json!(40)),
            node(23, "camera", "Audio/Source", json!(41)),
            { "id": 24, "info": null },
            { "id": 40, "info": {
                "props": { "alsa.driver_name": driver },
                "params": {
                    "Profile": [{ "name": profile }],
                    "EnumProfile": [
                        { "index": 0, "name": "off", "priority": 0, "available": "yes" },
                        { "index": 1, "name": "surround", "priority": 900, "available": "no" },
                        { "index": 2, "name": "stereo", "priority": 500, "available": "unknown" },
                        { "index": 3, "name": "mono", "priority": 50, "available": "yes" },
                        { "index": 4, "name": "pro-audio", "priority": 1, "available": "yes" },
                    ],
                },
            } },
        ])
        .to_string()
    }

    #[test]
    fn switches_the_card_of_the_output() {
        let dump = dump("snd_usb_audio", "stereo");
        let card = Card::current(&dump).unwrap();
        assert!(!card.on);
        assert_eq!(card.switch(true), ["wpctl", "set-profile", "40", "4"]);
        // The best one that can be used.
        assert_eq!(card.switch(false), ["wpctl", "set-profile", "40", "2"]);
        assert_eq!(card.first(&dump, "Audio/Sink"), Some(21));
        assert_eq!(card.first(&dump, "Audio/Source"), Some(22));
        assert!(!card.is_input(&dump));
    }

    #[test]
    fn knows_when_it_is_on_and_where_it_is_of_no_use() {
        assert!(
            Card::current(&dump("snd_usb_audio", "pro-audio"))
                .unwrap()
                .on
        );
        assert_eq!(Card::current(&dump("snd_hda_intel", "stereo")), None);
        assert_eq!(Card::current("[]"), None);
        assert_eq!(Card::current(""), None);
    }
}
