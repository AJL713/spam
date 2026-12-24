#!/usr/bin/env python3
"""Tests rig.py against a fake handheld: a folder, and an adb that runs commands in it.
A restart of the fake runs the real card/System/launch_frontend.sh."""
import os
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import rig as rig_module
from rig import Rig, RigError, find_system, judge_nap

LAUNCH = Path(__file__).parents[2] / "card/System/launch_frontend.sh"

ADB = """#!{python}
import os, shutil, subprocess, sys
root, args = {root!r}, sys.argv[1:]
env = dict(os.environ, PATH=root + "/bin:" + os.environ["PATH"])
if args[0] in ("shell", "exec-out"):
    if os.path.exists(root + "/dead"):
        sys.exit("error: no devices/emulators found")
    sys.exit(subprocess.run(["sh", "-c", args[1]], env=env).returncode)
src, dst = args[1:3]
if args[0] == "push" and os.path.exists(root + "/bad-cable"):
    if os.path.isdir(src):
        shutil.copytree(src, dst)
        open(dst + "/slot", "w").write("half")
        sys.exit(0)
if args[0] == "push" and os.path.exists(root + "/bad-list") and ".manifest" in dst:
    open(dst, "w").close()
    sys.exit(0)
if os.path.isdir(src):
    shutil.copytree(src, dst)
else:
    shutil.copy(src, dst)
"""

# The restart: a new boot id, then the launch script, whose slot draws a first picture.
REBOOT = """#!/bin/sh
n=$(($(cat {root}/count 2>/dev/null || echo 0) + 1))
echo $n > {root}/count
echo boot-$n > {root}/proc/sys/kernel/random/boot_id
rm -f {root}/run/*
[ -f {root}/on-boot ] && N=$n sh {root}/on-boot
SLOT_ROOT={root}/mnt/sdcard AGS_RUN={root}/run AGS_SPLASH=true AGS_HOLD=0 AGS_SYNC=true \\
	AGS_LOADER={root}/bin/loader sh {root}/mnt/sdcard/System/launch_frontend.sh >/dev/null 2>&1
exit 0
"""


def write(path, text, mode=0o644):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)
    path.chmod(mode)


def make_build(folder, name):
    write(folder / "README.txt", "guide")
    write(folder / "System/slot", name)
    write(folder / "System/launch_frontend.sh", LAUNCH.read_text())
    write(folder / "System/bezels/640x480.png", name)
    for script in ("led", "lid", "btaudio"):
        write(folder / f"System/{script}.sh", "exit 0\n")


CORE_PATTERN = Path("/proc/sys/kernel/core_pattern")


def setUpModule():
    """As root the launch script would change this computer's crash setting. Put it back."""
    if os.access(CORE_PATTERN, os.W_OK):
        was = CORE_PATTERN.read_text()
        unittest.addModuleCleanup(CORE_PATTERN.write_text, was)


class RigTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name) / "device"
        self.out = Path(tmp.name) / "out"
        self.build = Path(tmp.name) / "spam-new"
        self.out.mkdir()
        self.card = self.root / "mnt/sdcard"
        make_build(self.card, "old")
        write(self.card / "System/gone.txt", "not in the new build")
        for path in ("Saves/GBA/Emerald.sav", "States/GBA/Emerald.st0", "Games/GBA/Emerald.gba",
                     "Config/spam.conf"):
            write(self.card / path, "mine")
        write(self.root / "proc/sys/kernel/random/boot_id", "boot-0")
        write(self.root / "run/boot-first-frame", "5.1")
        write(self.card / "Logs/btaudio.log", "1 the radio or its services did not start\n")
        make_build(self.build, "new")
        fakes = {
            "adb": ADB.format(python=sys.executable, root=str(self.root)),
            "reboot": REBOOT.format(root=self.root),
            "loader": f"#!/bin/sh\n[ -f {self.root}/black ] || echo 5.2 > "
                      f"{self.root}/run/boot-first-frame\n",
            "ewdb-getprop": "#!/bin/sh\necho rgsp\n",
            "ewdb-screencap": "#!/bin/sh\nprintf '\\211PNG same'\n",
            "ewdb-input": f'#!/bin/sh\ngrep -q "^$2 = " "$EWDB_CONFIG" && echo "$2" >> '
                          f"{self.root}/pressed\n",
            "rmmod": "#!/bin/sh\n", "sync": "#!/bin/sh\n", "sleep": "#!/bin/sh\n",
            "dmesg": "#!/bin/sh\necho kernel\n", "hciconfig": "#!/bin/sh\n",
        }
        for name, text in fakes.items():
            write(self.root / "bin" / name, text, 0o755)
        self.rig = Rig([str(self.root / "bin/adb")], root=str(self.root), out=self.out, poll=0.02)

    def read(self, path):
        return (self.card / path).read_text()

    def players_files(self):
        return {p.relative_to(self.card).as_posix(): p.read_text()
                for d in ("Saves", "States", "Games", "Config")
                for p in (self.card / d).rglob("*") if p.is_file()}

    def test_install_replaces_system_and_nothing_else(self):
        before = self.players_files()
        self.rig.install(self.build)
        self.assertEqual(self.read("System/slot"), "new")
        self.assertEqual(self.read("System/bezels/640x480.png"), "new")
        self.assertFalse((self.card / "System/gone.txt").exists())
        self.assertFalse((self.card / "System.new").exists())
        self.assertEqual(self.players_files(), before)
        self.assertEqual((self.out / "backup/Saves/GBA/Emerald.sav").read_text(), "mine")

    def test_a_bad_copy_is_never_installed(self):
        write(self.root / "bad-cable", "")
        with self.assertRaisesRegex(RigError, "does not match"):
            self.rig.install(self.build)
        self.assertEqual(self.read("System/slot"), "old")
        self.assertFalse((self.card / "System.new").exists())

    def test_a_list_cut_short_never_empties_system(self):
        write(self.root / "bad-list", "")
        with self.assertRaisesRegex(RigError, "list of files"):
            self.rig.install(self.build)
        self.rig.reboot(timeout=5)
        self.assertEqual(self.read("System/slot"), "old")

    def test_no_backup_no_install(self):
        real = self.rig.shell
        self.rig.shell = lambda c, **kw: "" if "[ -d" in c else real(c, **kw)
        with self.assertRaisesRegex(RigError, "could not tell"):
            self.rig.install(self.build)
        self.assertFalse((self.card / "System.new").exists())

    def test_a_restart_half_way_through_a_copy_keeps_the_old_build(self):
        write(self.card / "System.new/slot", "half")
        self.rig.reboot(timeout=5)
        self.assertEqual(self.read("System/slot"), "old")
        self.assertFalse((self.card / "System.new").exists())

    def test_builds_that_could_wipe_a_card_are_refused(self):
        (self.build / "Saves").mkdir()
        with self.assertRaisesRegex(RigError, "found Saves"):
            find_system(self.build, self.out)

    def test_zip_inside_zip(self):
        inner = self.out / "spam-new.zip"
        with zipfile.ZipFile(inner, "w") as z:
            for p in self.build.rglob("*"):
                z.write(p, Path("spam-new") / p.relative_to(self.build))
        outer = self.out / "artifact.zip"
        with zipfile.ZipFile(outer, "w") as z:
            z.write(inner, inner.name)
        self.assertEqual((find_system(outer, self.out / "t") / "slot").read_text(), "new")

    def test_zip_that_climbs_out_is_refused(self):
        bad = self.out / "bad.zip"
        with zipfile.ZipFile(bad, "w") as z:
            z.writestr("../evil", "x")
        with self.assertRaisesRegex(RigError, "unsafe"):
            find_system(bad, self.out / "t")

    def test_boots_count_only_new_bluetooth_failures(self):
        write(self.root / "on-boot", f'[ $N = 2 ] && echo "9 the radio or its services did not '
              f'start" >> {self.card}/Logs/btaudio.log\ntrue\n')
        got = self.rig.boots(3, settle=0)
        self.assertEqual([r["ok"] for r in got["boots"]], [True, False, True])
        self.assertEqual(got["failed"], 1)
        self.assertEqual([r["bluetooth"] for r in got["boots"]],
                         ["not judged", "failed", "not judged"])
        self.assertEqual(got["bluetooth_not_judged"], 2)

    def test_boots_see_a_crash(self):
        write(self.root / "on-boot", f"mkdir -p {self.card}/Logs/crash\n"
              f": > {self.card}/Logs/crash/core-$N\n")
        self.assertEqual(self.rig.boots(1, settle=0)["boots"][0]["crashes"], ["core-1"])

    def test_boots_see_another_program_crash(self):
        write(self.card / "Logs/crash/cores.log", "bluetoothd\n")
        write(self.root / "on-boot", f"echo bluetoothd >> {self.card}/Logs/crash/cores.log\n")
        got = self.rig.boots(1, settle=0)["boots"][0]
        self.assertEqual((got["crashes"], got["ok"]), (["bluetoothd"], False))

    def test_boots_go_on_after_a_black_screen(self):
        write(self.root / "black", "")
        real, self.rig.reboot = self.rig.reboot, lambda: real(timeout=0.2)
        got = self.rig.boots(3, settle=0)
        self.assertEqual((got["ran"], got["failed"]), (3, 3))

    def test_a_restart_needs_an_answer_first(self):
        write(self.root / "dead", "")
        with self.assertRaisesRegex(RigError, "before the restart"):
            self.rig.reboot(timeout=0.2)

    def test_boots_stop_when_the_handheld_does_not_come_back(self):
        write(self.root / "on-boot", f": > {self.root}/dead\n")
        real, self.rig.reboot = self.rig.reboot, lambda: real(timeout=0.2)
        got = self.rig.boots(5, settle=0)
        self.assertEqual((got["ran"], got["failed"]), (1, 1))
        self.assertIn("did not come back", got["boots"][0]["error"])

    def test_a_black_screen_is_a_failure(self):
        write(self.root / "black", "")
        with self.assertRaisesRegex(RigError, "drew nothing"):
            self.rig.reboot(timeout=0.2)

    def test_walk_presses_and_takes_pictures(self):
        got = self.rig.walk(["shot one", "press menu A", "", "# note", "shot two"])
        self.assertEqual((self.root / "pressed").read_text().split(), ["MENU", "BUTTON_A"])
        self.assertEqual(len(got["shots"]), 2)
        self.assertEqual(got["notes"], ["two looks the same as one"])

    def test_an_unknown_button_presses_nothing(self):
        with self.assertRaisesRegex(RigError, "unknown button Q"):
            self.rig.press(["A", "Q"])
        self.assertFalse((self.root / "pressed").exists())

    def test_every_button_has_the_code_slot_reads(self):
        source = (Path(__file__).parents[2] / "crates/slot/src/input/evdev.rs").read_text()
        table = source.split("pub fn code_to_btn")[1].split("}")[0]
        names = {0x130: "SOUTH", 0x131: "EAST", 0x132: "C", 0x133: "NORTH", 0x134: "WEST",
                 0x135: "Z", 0x136: "TL", 0x137: "TR", 0x138: "TL2", 0x139: "TR2",
                 0x13a: "SELECT", 0x13b: "START"}
        seen = 0
        for line in table.splitlines():
            code, arrow, button = line.strip().rstrip(",").partition(" => Btn::")
            if arrow and code.startswith("0x"):
                self.assertEqual(rig_module.KEYS[button.upper()][1],
                                 f"{rig_module.PAD} BTN_{names[int(code, 16)]}")
                seen += 1
        self.assertEqual(seen, 11)

    def test_another_device_is_refused(self):
        write(self.root / "bin/ewdb-getprop", "#!/bin/sh\necho rg28xx\n", 0o755)
        with self.assertRaisesRegex(RigError, "not an RG SP"):
            self.rig.require_rgsp()

    def test_nap_sets_every_clock_and_reports(self):
        for r in ("rtc0", "rtc1"):
            write(self.root / f"sys/class/rtc/{r}/since_epoch", "1000")
            write(self.root / f"sys/class/rtc/{r}/wakealarm", "")
        write(self.root / "sys/power/state", "")
        # The fake does not sleep, so the time on the clock does not move.
        got = self.rig.nap(60, "rtc1")
        self.assertEqual((got["slept_s"], got["ok"]), (0, False))
        self.assertEqual((self.root / "sys/power/state").read_text().strip(), "mem")
        with self.assertRaisesRegex(RigError, "rtc7 is not a clock"):
            self.rig.nap(60, "rtc7")

    def test_nap_verdicts(self):
        self.assertTrue(judge_nap("slept=61 rc=0", 60, "rtc1", 60)["ok"])
        self.assertIn("another clock", judge_nap("slept=121 rc=0", 60, "rtc0", 60)["verdict"])
        self.assertIn("something else", judge_nap("slept=30 rc=0", 60, "rtc0", 60)["verdict"])

    def test_the_nap_script_is_valid_shell(self):
        text = rig_module.NAP.format(rtc="/r", clock="rtc0", seconds=1, late=2, result="/x",
                                     sd="/s", sys="/y")
        self.assertEqual(subprocess.run(["sh", "-n"], input=text.encode()).returncode, 0)


if __name__ == "__main__":
    unittest.main()
