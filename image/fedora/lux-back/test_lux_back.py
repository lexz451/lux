"""Tests of what lux-back decides, on made-up /boot folders and systems.
Going back itself needs Btrfs and restarts: those were tried in a VM (../README.md).

    python3 test_lux_back.py [path of lux-back]
"""

import importlib.machinery
import importlib.util
import json
import sys
import tempfile
import unittest
from datetime import datetime
from pathlib import Path

from btrfs_patrol.config import parse
from btrfs_patrol.snapshots import Snapshot, SnapshotStore

PROGRAM = sys.argv.pop(1) if len(sys.argv) > 1 else str(Path(__file__).with_name("lux-back"))
sys.dont_write_bytecode = True
loader = importlib.machinery.SourceFileLoader("lux_back", PROGRAM)
lux = importlib.util.module_from_spec(importlib.util.spec_from_loader("lux_back", loader))
loader.exec_module(lux)

ID = "0ef325d9959d417a83d87af23eb56c2a"
OLD, NEW = "7.2.11-300.fc45.aarch64", "7.3.9-300.fc45.aarch64"
NORMAL = """title Fedora Linux ({0}) 45 (Forty Five)
version {0}
linux /vmlinuz-{0}
initrd /initramfs-{0}.img $tuned_initrd
options root=UUID=12 rw rootflags=compress=zstd:1,subvol=root rd.luks.uuid=luks-3 resume=UUID=4 quiet
grub_users $grub_users
grub_class fedora
"""


class Case(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.top = Path(folder.name)
        lux.BOOT = self.top / "boot"
        lux.MENU = lux.BOOT / "loader/entries"
        lux.SPARES = lux.BOOT / "lux-back"
        lux.MENU.mkdir(parents=True)
        (self.top / "store").mkdir()
        lux.CONFIG = parse({})
        lux.STORE = SnapshotStore(self.top / "store")
        lux.settle_boot = lambda: None

    def install(self, kernel):
        for name in lux.FILES:
            (lux.BOOT / name.format(kernel)).write_text(f"{name} {kernel}")
        (lux.MENU / f"{ID}-{kernel}.conf").write_text(NORMAL.format(kernel))

    def system(self, name, *kernels):
        for kernel in kernels:
            (self.top / name / "usr/lib/modules" / kernel).mkdir(parents=True)
            (self.top / name / "usr/lib/modules" / kernel / "modules.dep").touch()
        return self.top / name

    def snapshot(self, number, kernel, *kernels, kind="dnf-pre"):
        self.system(f"store/{number}/snapshot", *kernels)
        lux.STORE.save(Snapshot(number, datetime(2026, 12, 25, 9, 5).astimezone(), kernel, kind, "install tree"))


class Kernels(Case):
    def test_newest_by_version_not_by_letters(self):
        for kernel in ("7.3.9-300.fc45.aarch64", "7.3.10-300.fc45.aarch64"):
            self.install(kernel)
        root = self.system("root", "7.3.9-300.fc45.aarch64", "7.3.10-300.fc45.aarch64")
        self.assertEqual(lux.choose_kernel(root), "7.3.10-300.fc45.aarch64")

    def test_the_one_it_ran_with_comes_first(self):
        self.install(OLD), self.install(NEW)
        self.assertEqual(lux.choose_kernel(self.system("root", OLD, NEW), OLD), OLD)

    def test_not_one_without_modules(self):
        self.install(OLD), self.install(NEW)
        self.assertEqual(lux.choose_kernel(self.system("root", OLD), NEW), OLD)

    def test_not_one_without_initramfs(self):
        self.install(OLD), self.install(NEW)
        (lux.BOOT / f"initramfs-{NEW}.img").write_text("")
        self.assertEqual(lux.choose_kernel(self.system("root", OLD, NEW), NEW), OLD)

    def test_none(self):
        self.assertIsNone(lux.choose_kernel(self.system("root", OLD)))

    def test_the_rescue_entry_is_no_kernel(self):
        self.install(OLD)
        (lux.MENU / f"{ID}-0-rescue.conf").touch()
        (lux.MENU / "Lux-back-3.conf").touch()
        self.assertEqual(lux.menu_kernels(), {OLD})


class Spares(Case):
    def test_a_damaged_and_a_removed_kernel_come_back(self):
        self.install(OLD)
        lux.save_spare(OLD)
        (lux.BOOT / f"initramfs-{OLD}.img").write_text("half")
        (lux.BOOT / f"vmlinuz-{OLD}").unlink()
        (lux.MENU / f"{ID}-{OLD}.conf").unlink()
        self.assertTrue(lux.can_start(OLD))
        self.assertEqual(lux.restore_kernel(OLD), f"{ID}-{OLD}")
        for name in lux.FILES:
            self.assertEqual((lux.BOOT / name.format(OLD)).read_text(), f"{name} {OLD}")
        self.assertEqual((lux.MENU / f"{ID}-{OLD}.conf").read_text(), NORMAL.format(OLD))

    def test_only_what_a_snapshot_needs_stays(self):
        lux.os.uname = lambda: type("U", (), {"release": NEW})
        self.install(OLD), self.install(NEW)
        lux.save_spare(OLD), lux.save_spare(NEW)
        self.snapshot(1, OLD, OLD)
        lux.write_menu()
        self.assertTrue(lux.normal_entry(OLD, lux.SPARES))
        lux.STORE.path(1).rename(self.top / "deleted")
        lux.write_menu()
        self.assertFalse(lux.normal_entry(OLD, lux.SPARES))
        self.assertTrue(lux.normal_entry(NEW, lux.SPARES))


class Menu(Case):
    def test_an_entry_starts_the_snapshot_read_only_from_the_spare_kernel(self):
        self.install(OLD)
        lux.save_spare(OLD)
        text = lux.entry_text(NORMAL.format(OLD), "Snapshot 3", "snapshots/3/snapshot")
        self.assertEqual(text, f"""title Snapshot 3
version {OLD}
linux /lux-back/vmlinuz-{OLD}
initrd /lux-back/initramfs-{OLD}.img $tuned_initrd
options root=UUID=12 rd.luks.uuid=luks-3 quiet ro rootflags=compress=zstd:1,subvol=snapshots/3/snapshot
""")

    def test_every_snapshot_has_one_and_old_ones_go(self):
        self.install(OLD)
        for number in (1, 2):
            self.snapshot(number, OLD, OLD)
        self.snapshot(3, NEW, NEW)
        (lux.MENU / "Lux-back-9.conf").touch()
        self.assertEqual(lux.write_menu(), [3])
        self.assertEqual({p.name for p in lux.MENU.glob("Lux-back-*")}, {"Lux-back-1.conf", "Lux-back-2.conf"})
        self.assertIn("title Snapshot 1, 25 Dec 09:05, before install tree\n", (lux.MENU / "Lux-back-1.conf").read_text())

    def test_which_snapshot_was_started(self):
        cmdline = self.top / "cmdline"
        lux.rollback.PROC_CMDLINE = cmdline
        cmdline.write_text("root=UUID=12 ro rootflags=compress=zstd:1,subvol=snapshots/12/snapshot\n")
        self.assertEqual(lux.started_snapshot(), 12)
        cmdline.write_text("root=UUID=12 ro rootflags=subvol=root\n")
        self.assertIsNone(lux.started_snapshot())


class Dnf(Case):
    def test_stops_without_a_new_snapshot(self):
        self.install(OLD)
        self.snapshot(4, OLD, OLD)
        for first in ("5", "", "${tmp.lux_back}"):
            with self.assertRaises(lux.Problem):
                lux.check_dnf(first)

    def test_stops_when_the_snapshot_could_not_be_started(self):
        self.snapshot(5, OLD, OLD)
        with self.assertRaises(lux.Problem):
            lux.check_dnf("5")

    def test_goes_on_with_one(self):
        self.install(OLD)
        self.snapshot(5, OLD, OLD)
        lux.check_dnf("5")


class Room(Case):
    def setUp(self):
        super().setUp()
        self.deleted, self.space = [], 100
        lux.STORE.delete = lambda number: (self.deleted.append(number), lux.STORE.path(number).rename(self.top / f"x{number}"))
        lux.free = lambda: self.space if len(self.deleted) < 2 else lux.MIN_FREE
        lux.rollback.PROC_CMDLINE = Path("/proc/version")
        lux.subprocess.run = lambda *a, **k: None

    def test_oldest_go_until_there_is_room(self):
        for number in (1, 2, 3, 4):
            self.snapshot(number, OLD, OLD)
        info = lux.STORE.path(1) / "info.json"
        info.write_text(json.dumps(json.loads(info.read_text()) | {"keep": True}))
        lux.tidy()
        self.assertEqual(self.deleted, [2, 3])

    def test_the_newest_stays(self):
        self.snapshot(1, OLD, OLD)
        lux.tidy()
        self.assertEqual(self.deleted, [])

    def test_three_daily_ones_stay(self):
        lux.free = lambda: lux.MIN_FREE
        self.snapshot(1, OLD, OLD)
        for number in (2, 3, 4, 5, 6):
            self.snapshot(number, OLD, OLD, kind="timer")
        lux.tidy()
        self.assertEqual(self.deleted, [2, 3])


if __name__ == "__main__":
    unittest.main()
