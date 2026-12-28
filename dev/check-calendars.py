#!/usr/bin/python3
"""Why does the calendar app show nothing? Run it in the luxdev session.

Goes the way a calendar goes: the account in Settings, its token, the calendars
Evolution Data Server made of it, and opening each. It prints states and numbers, no
names, addresses or events, so that its output can be shared.
"""

import datetime

import gi

gi.require_version("ECal", "2.0")
gi.require_version("EDataServer", "1.2")
gi.require_version("ICalGLib", "3.0")
from gi.repository import ECal, EDataServer, Gio, GLib  # noqa: E402

GOA = "org.gnome.OnlineAccounts"


def accounts():
    bus = Gio.bus_get_sync(Gio.BusType.SESSION)

    def call(path, interface, method, args, wait=30000):
        return bus.call_sync(GOA, path, interface, method, args, None, 0, wait, None).unpack()

    objects = call("/org/gnome/OnlineAccounts", "org.freedesktop.DBus.ObjectManager", "GetManagedObjects", None)[0]
    found = 0
    for path, interfaces in objects.items():
        account = interfaces.get(f"{GOA}.Account")
        if not account:
            continue
        found += 1
        print(f"account {found}: {account['ProviderType']}")
        print(f"  calendar: {'off in Settings' if account.get('CalendarDisabled') else 'on'},", end=" ")
        print("offered" if f"{GOA}.Calendar" in interfaces else "NOT offered by this account")
        print(f"  needs a new sign-in: {account.get('AttentionNeeded')}")
        try:
            call(path, f"{GOA}.Account", "EnsureCredentials", None)
            print("  credentials: good")
        except GLib.Error as err:
            print(f"  credentials: REFUSED ({Gio.dbus_error_get_remote_error(err)})")
    if not found:
        print("no online accounts")


def calendars():
    registry = EDataServer.SourceRegistry.new_sync(None)
    for source in registry.list_sources(EDataServer.SOURCE_EXTENSION_COLLECTION):
        collection = source.get_extension(EDataServer.SOURCE_EXTENSION_COLLECTION)
        print(f"collection {collection.get_backend_name()}: enabled {source.get_enabled()},", end=" ")
        print(f"calendars {collection.get_calendar_enabled()}")
    for number, source in enumerate(registry.list_sources(EDataServer.SOURCE_EXTENSION_CALENDAR), 1):
        backend = source.get_extension(EDataServer.SOURCE_EXTENSION_CALENDAR).get_backend_name()
        enabled = registry.check_enabled(source)
        print(f"calendar {number}: {backend}, enabled {enabled},", end=" ", flush=True)
        if not enabled or backend in ("contacts", "weather"):
            print("not opened")
            continue
        try:
            client = ECal.Client.connect_sync(source, ECal.ClientSourceType.EVENTS, 15, None)
            now = datetime.datetime.now(datetime.timezone.utc)
            start, end = ((now + datetime.timedelta(days=d)).strftime("%Y%m%dT%H%M%SZ") for d in (-30, 30))
            query = f'(occur-in-time-range? (make-time "{start}") (make-time "{end}"))'
            _, events = client.get_object_list_as_comps_sync(query, None)
            print(f"online {client.is_online()}, {len(events)} events within 30 days")
        except GLib.Error as err:
            print(f"FAILED ({err.domain} {err.code})")


for step in (accounts, calendars):
    try:
        step()
    except GLib.Error as err:
        print(f"{step.__name__}: FAILED ({err.domain} {err.code})")
