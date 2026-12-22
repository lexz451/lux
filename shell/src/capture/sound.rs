//! Which PipeWire device a recording listens to, through WirePlumber's
//! `wpctl`, as the shell's volume does.

use std::ffi::OsStr;

use gtk::gio;

use crate::config::Sound;

/// The default device's name in PipeWire. None for no sound, or when the
/// computer has no such device.
pub async fn device(sound: Sound) -> Option<String> {
    let default = match sound {
        Sound::Off => return None,
        // wf-recorder records what a speaker plays when given one.
        Sound::Computer => "@DEFAULT_AUDIO_SINK@",
        Sound::Microphone => "@DEFAULT_AUDIO_SOURCE@",
    };
    let args = ["wpctl", "inspect", default].map(OsStr::new);
    let flags = gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_SILENCE;
    let process = gio::Subprocess::newv(&args, flags).ok()?;
    let (output, _) = process.communicate_utf8_future(None).await.ok()?;
    node_name(&output?).map(str::to_owned)
}

/// `wpctl inspect` prints a line for each property: `  * node.name = "..."`.
fn node_name(output: &str) -> Option<&str> {
    output
        .lines()
        .find_map(|line| line.split_once("node.name = \""))
        .map(|(_, rest)| rest.trim_end().trim_end_matches('"'))
        .filter(|name| !name.is_empty())
}

#[cfg(test)]
mod tests {
    use super::node_name;

    #[test]
    fn finds_the_name() {
        let output = "id 52, type PipeWire:Interface:Node\n    node.description = \"Speaker\"\n  \
                      * node.name = \"alsa_output.pci-0.analog\"\n    object.id = \"52\"\n";
        assert_eq!(node_name(output), Some("alsa_output.pci-0.analog"));
        assert_eq!(node_name("Object '0' not found\n"), None);
    }
}
