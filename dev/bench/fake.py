"""A made-up D-Bus service for the tests, such as NetworkManager or a music player: its
properties and answers come from a file, its calls are written down.

usage: fake.py session|system DESCRIPTION.json LOG

The description: {"name": "org.example", "objects": {"/path": {"org.example.Interface":
{"properties": {"Name": "'text'"}, "methods": {"Do": [["s"], ["u"], "(uint32 1,)"]}}}}}. Values
are GVariant's text, methods have the types of what goes in and out, and the answer; "hang"
never answers. On the standard input, a line each: `PATH INTERFACE PROPERTY VALUE` changes a
property and tells it, `emit PATH INTERFACE SIGNAL VALUE` sends a signal.
"""

import json
import sys

import gi

gi.require_version("Gio", "2.0")
gi.require_version("GLibUnix", "2.0")
from gi.repository import Gio, GLib, GLibUnix

which, description, log = sys.argv[1:]
with open(description) as file:
    service = json.load(file)
bus = Gio.bus_get_sync(Gio.BusType.SYSTEM if which == "system" else Gio.BusType.SESSION)
log = open(log, "a", buffering=1)
objects = service["objects"]


def value(text):
    return GLib.Variant.parse(None, text)


def xml(name, interface):
    lines = [f"<node><interface name='{name}'>"]
    for key, text in interface.get("properties", {}).items():
        lines.append(f"<property name='{key}' type='{value(text).get_type_string()}' access='readwrite'/>")
    for method, (takes, gives, _) in interface.get("methods", {}).items():
        args = [f"<arg type='{kind}' direction='{way}'/>"
                for kinds, way in ((takes, "in"), (gives, "out")) for kind in kinds]
        lines.append(f"<method name='{method}'>{''.join(args)}</method>")
    return "".join(lines) + "</interface></node>"


def changed(path, name, key):
    text = objects[path][name]["properties"][key]
    news = GLib.Variant("(sa{sv}as)", (name, {key: value(text)}, []))
    bus.emit_signal(None, path, "org.freedesktop.DBus.Properties", "PropertiesChanged", news)


def called(_bus, _sender, path, name, method, arguments, call):
    print(method, arguments.print_(False), file=log)
    answer = objects[path][name]["methods"][method][2]
    if answer != "hang":
        call.return_value(value(answer) if answer else None)


def read(_bus, _sender, path, name, key):
    return value(objects[path][name]["properties"][key])


def write(_bus, _sender, path, name, key, new):
    print("set", key, new.print_(False), file=log)
    # One that takes it and does nothing, as browsers do with their volume.
    if key not in service.get("deaf", []):
        objects[path][name]["properties"][key] = new.print_(True)
        changed(path, name, key)
    return True


for path, interfaces in objects.items():
    for name, interface in interfaces.items():
        node = Gio.DBusNodeInfo.new_for_xml(xml(name, interface))
        bus.register_object(path, node.interfaces[0], called, read, write)


def told(_source, _condition):
    line = sys.stdin.readline()
    if not line:
        loop.quit()
        return False
    if line.startswith("emit "):
        _, path, name, signal, text = line.rstrip("\n").split(" ", 4)
        bus.emit_signal(None, path, name, signal, value(text))
    else:
        path, name, key, text = line.rstrip("\n").split(" ", 3)
        objects[path][name]["properties"][key] = text
        changed(path, name, key)
    return True


loop = GLib.MainLoop()
GLibUnix.fd_add_full(GLib.PRIORITY_DEFAULT, 0, GLib.IOCondition.IN | GLib.IOCondition.HUP, told)
Gio.bus_own_name_on_connection(bus, service["name"], Gio.BusNameOwnerFlags.NONE,
                               lambda *_: print("ready", flush=True), lambda *_: loop.quit())
loop.run()
