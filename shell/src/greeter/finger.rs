//! Whether someone has a finger enrolled, from fprintd. Only to say so: PAM asks
//! for the finger and checks it (image/files/etc/pam.d/lux-finger).

use gtk::prelude::*;
use gtk::{gio, glib};

const NAME: &str = "net.reactivated.Fprint";
/// Without an answer by then, nothing is said.
const TIMEOUT: i32 = 5000;

/// False too without fprintd or a reader.
pub async fn enrolled(user: &str) -> bool {
    fingers(user).await.unwrap_or(false)
}

async fn fingers(user: &str) -> Result<bool, glib::Error> {
    let bus = gio::bus_get_future(gio::BusType::System).await?;
    let call = |path: String, interface: &'static str, method: &'static str, args| {
        let bus = bus.clone();
        async move {
            let flags = gio::DBusCallFlags::NONE;
            bus.call_future(
                Some(NAME),
                &path,
                interface,
                method,
                Some(&args),
                None,
                flags,
                TIMEOUT,
            )
            .await
        }
    };
    let manager = "/net/reactivated/Fprint/Manager".to_owned();
    let none = ().to_variant();
    let devices = call(
        manager,
        "net.reactivated.Fprint.Manager",
        "GetDevices",
        none,
    )
    .await?;
    for device in devices.child_value(0).iter() {
        let device = device.str().unwrap_or_default().to_owned();
        let user = (user,).to_variant();
        // An error says that there are none.
        let fingers = call(
            device,
            "net.reactivated.Fprint.Device",
            "ListEnrolledFingers",
            user,
        );
        if fingers
            .await
            .is_ok_and(|fingers| fingers.child_value(0).n_children() > 0)
        {
            return Ok(true);
        }
    }
    Ok(false)
}
