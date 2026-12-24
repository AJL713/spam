#!/usr/bin/env python3
"""Tests spam on an RG SP over a USB-C cable. See tools/rig/README.md.

Needs Python 3.9 or later and adb on the computer, nothing else.
"""
import argparse
import datetime
import hashlib
import json
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import time
import zipfile
from collections import Counter
from pathlib import Path, PurePosixPath

# slot reads the buttons from these codes (crates/slot/src/input/evdev.rs, code_to_btn).
# The kernel's name for a code need not match the button: 0x134 is BTN_WEST but is L1 here.
PAD = "ANBERNIC-keys"
KEYS = {
    "A": ("BUTTON_A", f"{PAD} BTN_SOUTH"),
    "B": ("BUTTON_B", f"{PAD} BTN_EAST"),
    "Y": ("BUTTON_Y", f"{PAD} BTN_C"),
    "X": ("BUTTON_X", f"{PAD} BTN_NORTH"),
    "L1": ("BUTTON_L1", f"{PAD} BTN_WEST"),
    "R1": ("BUTTON_R1", f"{PAD} BTN_Z"),
    "SELECT": ("BUTTON_SELECT", f"{PAD} BTN_TL"),
    "START": ("BUTTON_START", f"{PAD} BTN_TR"),
    "MENU": ("MENU", f"{PAD} BTN_TL2"),
    "L2": ("BUTTON_L2", f"{PAD} BTN_SELECT"),
    "R2": ("BUTTON_R2", f"{PAD} BTN_START"),
    "UP": ("DPAD_UP", f"{PAD} ABS_HAT0Y -1"),
    "DOWN": ("DPAD_DOWN", f"{PAD} ABS_HAT0Y 1"),
    "LEFT": ("DPAD_LEFT", f"{PAD} ABS_HAT0X -1"),
    "RIGHT": ("DPAD_RIGHT", f"{PAD} ABS_HAT0X 1"),
}

# Lines of btaudio.log that mean Bluetooth did not come up.
BT_BAD = r"did not start|abort|core dumped|no default controller"

DEFAULT_WALK = ["shot shelf", "press RIGHT", "shot shelf-right", "press MENU", "shot menu",
                "press B", "shot after-menu"]


class RigError(Exception):
    """Something the person running the rig has to know about."""


class Rig:
    def __init__(self, adb, serial=None, root="", out="rig-out", poll=1.0):
        self.adb = list(adb)
        if serial:
            self.adb += ["-s", serial]
        self.sd = f"{root}/mnt/sdcard"
        self.run_dir = f"{root}/run"
        self.sys = f"{root}/sys"
        self.proc = f"{root}/proc"
        self.poll = poll
        self.out = Path(out)

    # --- talking to the handheld

    def host(self, *args, timeout=60, check=True, binary=False):
        try:
            done = subprocess.run(self.adb + list(args), stdin=subprocess.DEVNULL,
                                  capture_output=True, timeout=timeout)
        except subprocess.TimeoutExpired:
            if check:
                raise RigError(f"no answer within {timeout} s: adb {args[0]}") from None
            return None
        if done.returncode != 0:
            if check:
                said = (done.stderr or done.stdout).decode(errors="replace").strip()
                raise RigError(f"adb {args[0]} failed: {said or done.returncode}")
            return None
        if binary:
            return done.stdout
        return done.stdout.decode(errors="replace").replace("\r\n", "\n").strip()

    def shell(self, command, **kw):
        return self.host("shell", command, **kw)

    def boot_id(self):
        return self.shell(f"cat {self.proc}/sys/kernel/random/boot_id", timeout=5, check=False)

    def wait_for(self, what, seconds, look):
        end = time.monotonic() + seconds
        while True:
            got = look()
            if got:
                return got
            if time.monotonic() >= end:
                raise RigError(f"{what} within {seconds} s")
            time.sleep(self.poll)

    def require_rgsp(self):
        if not self.boot_id():
            raise RigError("no handheld answers over USB. Power it fully off, connect a data "
                           "cable, then turn it on. A cable connected later may not work.")
        device = self.shell("ewdb-getprop ro.product.device", check=False)
        if device != "rgsp":
            raise RigError(f"this is not an RG SP on BaseOS (it says {device or 'nothing'!r})")

    # --- commands

    def status(self):
        read = lambda path: self.shell(f"cat {path}", check=False) or ""
        return {
            "baseos": self.shell("ewdb-getprop ro.build.version.release", check=False),
            "uptime_s": (read(f"{self.proc}/uptime").split() or [""])[0],
            "first_frame_s": read(f"{self.run_dir}/boot-first-frame"),
            "battery": read(f"{self.sys}/class/power_supply/axp2202-battery/capacity"),
            "hallkey": read(f"{self.sys}/class/power_supply/axp2202-battery/hallkey"),
            "card": read(f"{self.proc}/mounts") and self.shell(
                f"grep ' {self.sd} ' {self.proc}/mounts", check=False),
            "card_speed": self.shell(
                f"grep -H -e clock -e timing {self.sys}/kernel/debug/mmc*/ios", check=False),
        }

    def shot(self, name):
        png = self.host("exec-out", "ewdb-screencap -p", binary=True)
        if not png.startswith(b"\x89PNG"):
            raise RigError("the screenshot is not a picture")
        path = self.out / f"{name}.png"
        path.write_bytes(png)
        return path

    def press(self, names):
        unknown = [n for n in names if n.upper() not in KEYS]
        if unknown:
            raise RigError(f"unknown button {unknown[0]}, use one of {' '.join(KEYS)}")
        conf = "[keys]\n" + "".join(f"{k} = {v}\n" for k, v in KEYS.values())
        path = f"{self.run_dir}/rig-keys.conf"
        for name in names:
            # /run is memory, so nothing of this stays on the handheld after a restart.
            self.shell(f"printf %s {shlex.quote(conf)} > {path} && "
                       f"EWDB_CONFIG={path} ewdb-input keyevent {KEYS[name.upper()][0]}")
            time.sleep(0.3 * min(self.poll, 1))

    def walk(self, steps):
        shots, notes = [], []
        for step in steps:
            word, _, rest = step.strip().partition(" ")
            if not word or word.startswith("#"):
                continue
            if word == "press":
                self.press(rest.split())
            elif word == "wait":
                time.sleep(float(rest))
            elif word == "shot":
                time.sleep(min(self.poll, 1))
                shots.append(self.shot(rest))
                if len(shots) > 1 and shots[-1].read_bytes() == shots[-2].read_bytes():
                    notes.append(f"{rest} looks the same as {shots[-2].stem}")
            else:
                raise RigError(f"unknown step {step!r}")
        return {"shots": [str(s) for s in shots], "notes": notes}

    def logs(self):
        dest = self.out / "Logs"
        self.host("pull", f"{self.sd}/Logs", str(dest), timeout=300)
        kernel = self.shell("dmesg", check=False)
        (self.out / "dmesg.txt").write_text(kernel or "", encoding="utf-8")
        return str(dest)

    def reboot(self, timeout=180):
        """Restarts and waits for spam's first picture. Returns the seconds it took to draw."""
        before = self.boot_id()
        if not before:
            raise RigError("the handheld stopped answering before the restart")
        # The Wi-Fi driver is unloaded first, as task deploy:device does, but may hang.
        self.shell("(rmmod 8821cs >/dev/null 2>&1 &); sleep 2; sync; reboot",
                   timeout=20, check=False)
        self.wait_for("the handheld did not come back over USB", timeout,
                      lambda: (self.boot_id() or before) != before)
        return self.wait_for("spam drew nothing", timeout, lambda: self.shell(
            f"cat {self.run_dir}/boot-first-frame", timeout=5, check=False))

    def lines(self, path):
        said = self.shell(f"wc -l < {path}", check=False)
        return int(said) if said and said.strip().isdigit() else 0

    def crashes(self):
        """slot's own crashes are files; coresave.sh adds a line to cores.log for the others."""
        folder = f"{self.sd}/Logs/crash"
        said = self.shell(f"ls {folder}; cat {folder}/cores.log", check=False)
        if said is None:
            said = self.shell(f"ls {folder}", check=False) or ""
        return Counter(x for x in said.split("\n") if x)

    def boots(self, count, settle=25, bad=BT_BAD):
        """Restarts `count` times. Bluetooth is judged from spam's own log, never by asking
        bluetoothctl: asking at the wrong moment is one of the bugs being looked for."""
        log = f"{self.sd}/Logs/btaudio.log"
        results = []
        for number in range(1, count + 1):
            result = {"boot": number, "ok": False}
            results.append(result)
            crashes, had = self.crashes(), self.lines(log)
            try:
                result["first_frame_s"] = self.reboot()
            except RigError as e:
                result["error"] = str(e)
                print(f"boot {number}/{count}: {e}", flush=True)
                if self.boot_id():
                    continue
                break  # Without USB nothing more can be learnt until someone looks at it.
            time.sleep(settle)
            if self.lines(log) < had:
                had = 0  # The log was started afresh.
            new = self.shell(f"tail -n +{had + 1} {log}", check=False) or ""
            result["bluetooth_log"] = new.split("\n") if new else []
            result["bluetooth_bad"] = [x for x in result["bluetooth_log"]
                                       if re.search(bad, x, re.IGNORECASE)]
            # No lines: no headset is paired, or spam got stuck before it could write any.
            result["bluetooth"] = ("failed" if result["bluetooth_bad"] else
                                   "ran" if new else "not judged")
            result["radio"] = self.shell("hciconfig hci0 | sed -n 3p", check=False)
            result["crashes"] = sorted((self.crashes() - crashes).elements())
            result["ok"] = not result["bluetooth_bad"] and not result["crashes"]
            print(f"boot {number}/{count}: {'ok' if result['ok'] else 'FAILED'}, "
                  f"first picture at {result['first_frame_s']} s, "
                  f"Bluetooth {result['bluetooth']}", flush=True)
        return {"asked": count, "ran": len(results), "failed": sum(not r["ok"] for r in results),
                "bluetooth_not_judged": sum(r.get("bluetooth") in (None, "not judged")
                                            for r in results),
                "boots": results}

    def install(self, build, backup=True):
        """Puts a build on through spam's own update path: the files go to System.new, the list
        of them last, and launch_frontend.sh swaps them in at the next start. A cable pulled
        half way leaves the old build in place, and only System is ever touched."""
        with tempfile.TemporaryDirectory() as tmp:
            system = find_system(Path(build), Path(tmp))
            files = sorted(p.relative_to(system).as_posix()
                           for p in system.rglob("*") if p.is_file())
            sums = {f: sha256(system / f) for f in files}
            if backup:
                self.backup()
            new = f"{self.sd}/System.new"
            self.shell(f"rm -rf {new}")
            self.host("push", str(system), new, timeout=600)
            self.shell("sync", timeout=120)
            said = self.shell(f"cd {new} && find . -type f -exec sha256sum {{}} +", timeout=300)
            there = {}
            for line in said.split("\n"):
                digest, _, name = line.partition("  ")
                there[name[2:] if name.startswith("./") else name] = digest
            if there != sums:
                self.shell(f"rm -rf {new}")
                raise RigError("the copy on the card does not match the build, nothing installed")
            listed = Path(tmp) / "manifest"
            listed.write_bytes(("\n".join(files) + "\n").encode())
            # launch_frontend.sh trusts any .manifest and deletes what it does not name, so the
            # list gets that name only once all of it is safely on the card.
            self.host("push", str(listed), f"{new}/.manifest.tmp")
            said = self.shell(f"sync; sha256sum {new}/.manifest.tmp", timeout=120)
            if said.split(" ")[0] != sha256(listed):
                self.shell(f"rm -rf {new}")
                raise RigError("the list of files did not copy whole, nothing installed")
            self.shell(f"mv {new}/.manifest.tmp {new}/.manifest && sync", timeout=120)
            first = self.reboot(timeout=300)
        now = (self.shell(f"sha256sum {self.sd}/System/slot") or "").split(" ")[0]
        if now != sums["slot"]:
            raise RigError("the handheld restarted but still has the old build, see "
                           "Logs/slot-session.log")
        return {"build": str(build), "files": len(files), "slot_sha256": now,
                "first_frame_s": first}

    def backup(self):
        dest = self.out / "backup"
        dest.mkdir()
        for folder in ("Saves", "States"):
            there = self.shell(f"if [ -d {self.sd}/{folder} ]; then echo yes; else echo no; fi")
            if there not in ("yes", "no"):
                raise RigError(f"could not tell whether the card has {folder}, nothing installed")
            if there == "yes":
                self.host("pull", f"{self.sd}/{folder}", str(dest / folder), timeout=1800)

    def nap(self, seconds, clock, rescue=60):
        """Sleeps the handheld and sees whether one clock's alarm wakes it on time. Every other
        clock is set `rescue` seconds later, so that a clock that cannot wake it is found out
        without anyone pressing POWER."""
        result = f"{self.sd}/Logs/rig-nap.txt"
        rtc = f"{self.sys}/class/rtc"
        if self.shell(f"[ -w {rtc}/{clock}/wakealarm ] && echo yes", check=False) != "yes":
            raise RigError(f"{clock} is not a clock with an alarm on this handheld")
        script = NAP.format(rtc=rtc, clock=clock, seconds=seconds, late=seconds + rescue,
                            result=result, sd=self.sd, sys=self.sys)
        self.shell(f"rm -f {result}; printf %s {shlex.quote(script)} > {self.run_dir}/rig-nap.sh;"
                   f" setsid sh {self.run_dir}/rig-nap.sh >/dev/null 2>&1 </dev/null &")
        try:
            said = self.wait_for("the handheld did not report back", seconds + rescue + 90,
                                 lambda: self.shell(f"cat {result}", timeout=5, check=False))
        except RigError as e:
            raise RigError(f"{e}. Press POWER; if it stays dark hold POWER 10 s and start it "
                           "with the cable connected, then look at Logs/rig-nap.txt") from None
        return judge_nap(said, seconds, clock, rescue)


# {rtc} etc. are filled in by nap(); awk and shell braces are doubled.
NAP = """sh {sd}/System/btaudio.sh sleep >/dev/null 2>&1
printf 16 > {sys}/class/power_supply/axp2202-battery/os_sleep 2>/dev/null
for r in {rtc}/rtc*; do
	[ -w $r/wakealarm ] || continue
	wait={late}
	[ "${{r##*/}}" = {clock} ] && wait={seconds}
	echo 0 > $r/wakealarm
	echo $(($(cat $r/since_epoch) + wait)) > $r/wakealarm
done
sync
t0=$(cat {rtc}/{clock}/since_epoch)
echo mem > {sys}/power/state
rc=$?
t1=$(cat {rtc}/{clock}/since_epoch)
for r in {rtc}/rtc*; do echo 0 > $r/wakealarm; done 2>/dev/null
sh {sd}/System/btaudio.sh wake >/dev/null 2>&1 &
echo "slept=$((t1 - t0)) rc=$rc" > {result}.tmp
mv {result}.tmp {result}
sync
"""


def judge_nap(said, seconds, clock, rescue):
    slept = int(re.search(r"slept=(-?\d+)", said).group(1))
    if abs(slept - seconds) <= 10:
        verdict, ok = f"{clock} woke it on time", True
    elif slept >= seconds + rescue - 10:
        verdict, ok = f"{clock} did not wake it, another clock did", False
    elif slept <= 5:
        verdict, ok = "it did not stay asleep (a USB cable may keep it awake)", False
    else:
        verdict, ok = "something else woke it", False
    return {"clock": clock, "asked_s": seconds, "slept_s": slept, "verdict": verdict, "ok": ok}


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def find_system(build, tmp):
    """The System folder of a build zip or an unzipped build. Anything a player's card could
    lose by is refused, as in card/check-tree.sh."""
    if build.is_file():
        tree = tmp / "build"
        with zipfile.ZipFile(build) as z:
            for name in z.namelist():
                p = PurePosixPath(name.replace("\\", "/"))
                if p.is_absolute() or ".." in p.parts or ":" in name:
                    raise RigError(f"the zip has an unsafe path: {name}")
            z.extractall(tree)
    elif build.is_dir():
        tree = build
    else:
        raise RigError(f"no such build: {build}")
    # GitHub's artifact holds one folder, or another zip, around the build.
    inside = list(tree.iterdir())
    if len(inside) == 1 and inside[0].name != "System":
        if inside[0].is_dir() or inside[0].suffix == ".zip":
            return find_system(inside[0], tmp / "inner")
    extra = [p.name for p in inside if p.name not in ("System", "README.txt")]
    if extra:
        raise RigError(f"a build may only hold System and README.txt, found {extra[0]}")
    for needed in ("slot", "launch_frontend.sh"):
        if not (tree / "System" / needed).is_file():
            raise RigError(f"the build has no System/{needed}")
    return tree / "System"


def parser():
    p = argparse.ArgumentParser(description="Tests spam on an RG SP over a USB-C cable.")
    p.add_argument("--adb", default="adb", help="where adb is, if it is not on the PATH")
    p.add_argument("--serial", help="which handheld, when more than one is connected")
    p.add_argument("--out", default="rig-out", help="folder for results (default: rig-out)")
    sub = p.add_subparsers(dest="command", required=True)
    sub.add_parser("status", help="what is connected; changes nothing")
    sub.add_parser("logs", help="copy the logs to the computer")
    c = sub.add_parser("shot", help="save a picture of the screen")
    c.add_argument("name", nargs="?", default="screen")
    c = sub.add_parser("press", help="press buttons, one after the other")
    c.add_argument("buttons", nargs="+")
    c = sub.add_parser("walk", help="press and take pictures by a list of steps")
    c.add_argument("file", nargs="?", help="one step a line: press A B, wait 2, shot name")
    c = sub.add_parser("boots", help="restart many times and count the failures")
    c.add_argument("count", type=int)
    c.add_argument("--settle", type=float, default=25, help="seconds to give Bluetooth")
    c.add_argument("--bad", default=BT_BAD, help="btaudio.log lines that count as a failure")
    c = sub.add_parser("install", help="put a build on the card and restart")
    c.add_argument("build", help="the build's zip or folder")
    c.add_argument("--no-backup", action="store_true", help="do not copy the saves off first")
    c = sub.add_parser("nap", help="sleep, and see whether a clock's alarm wakes it")
    c.add_argument("clock", help="rtc0 or rtc1")
    c.add_argument("--seconds", type=int, default=60)
    return p


def main(argv=None):
    args = parser().parse_args(argv)
    adb = shutil.which(args.adb)
    if not adb:
        print("adb was not found. Install Android platform-tools, or name it with --adb.",
              file=sys.stderr)
        return 2
    stamp = datetime.datetime.now().strftime("%Y%m%d-%H%M%S")
    out = Path(args.out) / f"{stamp}-{args.command}"
    out.mkdir(parents=True)
    rig = Rig([adb], args.serial, out=out)
    try:
        rig.require_rgsp()
        if args.command == "status":
            result = rig.status()
        elif args.command == "logs":
            result = {"logs": rig.logs()}
        elif args.command == "shot":
            result = {"shot": str(rig.shot(args.name))}
        elif args.command == "press":
            rig.press(args.buttons)
            result = {"pressed": args.buttons}
        elif args.command == "walk":
            steps = Path(args.file).read_text().splitlines() if args.file else DEFAULT_WALK
            result = rig.walk(steps)
        elif args.command == "boots":
            result = rig.boots(args.count, args.settle, args.bad)
            result["ok"] = result["failed"] == 0
        elif args.command == "install":
            result = rig.install(args.build, backup=not args.no_backup)
        else:
            result = rig.nap(args.seconds, args.clock)
    except (RigError, OSError, zipfile.BadZipFile) as e:
        result = {"ok": False, "error": str(e)}
    result.setdefault("ok", True)
    (out / "result.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
    print(json.dumps(result, indent=2))
    print(f"saved in {out}")
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    sys.exit(main())
