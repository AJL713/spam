#!/bin/sh
set -eu

HERE="$(cd "$(dirname "$0")" && pwd)"
SCRIPT="$HERE/System/btaudio.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT HUP INT TERM
FAILS=0
MAC="AA:BB:CC:DD:EE:FF"

fail() {
	echo "FAIL: $*"
	FAILS=$((FAILS + 1))
}

# bluetoothctl once bluetoothd has the adapter.
READY='show) echo "Controller 00:11:22:33:44:55 rgsp [default]";;'

# Each fake logs its arguments, then runs the lines it was given.
make_fake() {
	name="$1"
	shift
	{
		echo '#!/bin/sh'
		echo "printf '%s\\n' \"\$*\" >> \"$TMP/$name.log\""
		for line in "$@"; do echo "$line"; done
		echo 'exit 0'
	} > "$TMP/bin/$name"
	chmod 755 "$TMP/bin/$name"
}

# What dbus-send prints for a headset whose transport takes absolute volume.
TRANSPORT='      dict entry(
         object path "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF/sep1/fd0"
         array [
            dict entry(
               string "org.bluez.MediaTransport1"
               array [
                  dict entry(
                     string "Device"
                     variant                         object path "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF"
                  )
                  dict entry(
                     string "Volume"
                     variant                         uint16 64
                  )'

# reset PAIRED CONNECTED PLAYABLE, each yes or no. PAIRED can also be "failed": the folder
# BlueZ leaves behind when pairing was refused.
reset() {
	rm -rf "$TMP/run" "$TMP/store" "$TMP/bin" "$TMP"/*.log
	mkdir -p "$TMP/run" "$TMP/store/00:11:22:33:44:55" "$TMP/bin"
	if [ "$1" = yes ]; then
		mkdir -p "$TMP/store/00:11:22:33:44:55/$MAC"
		printf '[General]\nName=Buds\nTrusted=true\n' > "$TMP/store/00:11:22:33:44:55/$MAC/info"
	elif [ "$1" = failed ]; then
		mkdir -p "$TMP/store/00:11:22:33:44:55/$MAC"
		printf '[General]\nName=Buds\n' > "$TMP/store/00:11:22:33:44:55/$MAC/info"
	fi
	mkdir -p "$TMP/store/00:11:22:33:44:55/cache"
	: > "$TMP/store/00:11:22:33:44:55/settings"
	if [ "$2" = yes ]; then
		make_fake bluetoothctl 'case "$1" in '"$READY"' info) echo "	Connected: yes"; echo "	Paired: yes";; esac'
	else
		make_fake bluetoothctl 'case "$1" in '"$READY"' info) echo "	Connected: no";; esac'
	fi
	if [ "$3" = yes ]; then
		make_fake bluealsa-aplay "echo 'bluealsa:DEV=$MAC,PROFILE=a2dp,SRV=org.bluealsa'"
	else
		make_fake bluealsa-aplay
	fi
	make_fake slotlink
	make_fake bluealsa
	make_fake systemctl
	make_fake pidof 'exit 1'
	make_fake killall
	make_fake dbus-send
	make_fake dmesg 'echo "[1.85] sunxi-wlan: power off"; echo "[2.30] Bluetooth: hci0 up"; echo "[2.40] usb: unrelated"'
}

bt() {
	AGS_RUN="$TMP/run" AGS_BT_STORE="$TMP/store" AGS_SLOTLINK="$TMP/bin/slotlink" \
		AGS_BLUETOOTHCTL="$TMP/bin/bluetoothctl" AGS_BLUEALSA="$TMP/bin/bluealsa" \
		AGS_BLUEALSA_APLAY="$TMP/bin/bluealsa-aplay" AGS_SYSTEMCTL="$TMP/bin/systemctl" \
		AGS_PIDOF="$TMP/bin/pidof" AGS_KILLALL="$TMP/bin/killall" AGS_BT_SETTLE_S=0 AGS_BT_LETGO_S=0 AGS_BT_READY_S="${READY_S:-0}" \
		AGS_SPAM_CONF="$TMP/spam.conf" AGS_BT_LOG="$TMP/btaudio.log" AGS_DBUS_SEND="$TMP/bin/dbus-send" \
		AGS_DMESG="$TMP/bin/dmesg" AGS_NET_SYS="$TMP/net" AGS_BT_SYS="$TMP/bt" AGS_BT_ASK_S=1 AGS_RELEASE="$TMP/release" \
		sh "$SCRIPT" "$@"
}

reset no no no
: > "$TMP/run/slotbt.audio"
: > "$TMP/run/slotbt.hold"
bt once || fail "once with nothing paired exited $?"
[ ! -e "$TMP/slotlink.log" ] || fail "nothing paired, but the radio was asked for"
[ ! -e "$TMP/run/slotbt.audio" ] || fail "nothing paired, but a route was left"
[ ! -e "$TMP/run/slotbt.hold" ] || fail "nothing paired, but the radio stayed held"

reset yes yes yes
bt once || fail "once with a connected headset exited $?"
grep -qx 'bt up' "$TMP/slotlink.log" || fail "did not ask slotlink for the radio"
grep -q 'start bluetooth' "$TMP/systemctl.log" || fail "did not start BlueZ"
grep -q -- '-p a2dp-source' "$TMP/bluealsa.log" || fail "did not start BlueALSA as an A2DP source"
[ -e "$TMP/run/slotbt.hold" ] || fail "a paired headset did not hold the radio"
[ "$(cat "$TMP/run/slotbt.audio" 2>/dev/null)" = "$MAC" ] || fail "connected headset was not routed"
grep -q connect "$TMP/bluetoothctl.log" && fail "reconnected a headset that was already connected"

reset yes no no
echo "$MAC" > "$TMP/run/slotbt.audio"
bt once || fail "once with a headset out of reach exited $?"
grep -q "connect $MAC" "$TMP/bluetoothctl.log" || fail "did not try to reconnect the paired headset"
[ ! -e "$TMP/run/slotbt.audio" ] || fail "a headset out of reach kept its route"
[ -e "$TMP/run/slotbt.hold" ] || fail "a paired headset out of reach released the radio"

reset yes yes no
bt once || fail "once before BlueALSA has a stream exited $?"
[ ! -e "$TMP/run/slotbt.audio" ] || fail "routed to a headset BlueALSA cannot play to"

reset yes yes yes
make_fake pidof 'exit 0'
bt once || fail "once with BlueALSA running exited $?"
[ ! -e "$TMP/bluealsa.log" ] || fail "started a second BlueALSA"

reset yes yes yes
make_fake slotlink 'exit 1'
echo "$MAC" > "$TMP/run/slotbt.audio"
bt once && fail "once succeeded although the radio did not start"
[ ! -e "$TMP/run/slotbt.audio" ] || fail "a dead radio kept its route"

reset no no no
bt pair "rm -rf /" 2>/dev/null && rc=0 || rc=$?
[ "$rc" = 2 ] || fail "pair took a bad address, exit $rc"
[ ! -e "$TMP/bluetoothctl.log" ] || fail "a bad address reached bluetoothctl"

reset yes yes yes
bt pair "$MAC" >/dev/null || fail "pair exited $?"
grep -q "pair $MAC" "$TMP/bluetoothctl.log" || fail "pair did not pair"
grep -q "trust $MAC" "$TMP/bluetoothctl.log" || fail "pair did not trust the headset"
[ "$(cat "$TMP/run/slotbt.audio" 2>/dev/null)" = "$MAC" ] || fail "a freshly paired headset was not routed"

# A refused pairing leaves a device folder that was never trusted. It is not paired: nothing
# reconnects to it, and the failed attempt is removed.
reset failed no no
bt once || fail "once after a failed pairing exited $?"
[ ! -e "$TMP/bluetoothctl.log" ] || fail "tried to reconnect a headset that never paired"
[ ! -e "$TMP/run/slotbt.hold" ] || fail "a headset that never paired held the radio"
bt pair "$MAC" >/dev/null 2>&1 && fail "pair succeeded although BlueZ did not report it paired"
grep -q "remove $MAC" "$TMP/bluetoothctl.log" || fail "a failed pairing was not removed"
grep -q "trust $MAC" "$TMP/bluetoothctl.log" && fail "trusted a headset that did not pair"
grep -q "not paired" "$TMP/btaudio.log" || fail "a failed pairing was not logged"
[ ! -e "$TMP/run/slotbt.busy" ] || fail "a failed pairing left the busy flag"
bt status | grep -q paired && fail "status lists a headset that never paired"

# A headset that does not answer is called three passes in a row, then once in six.
reset yes no no
for n in 1 2 3 4 5 6; do bt once || fail "pass $n with a headset out of reach exited $?"; done
[ "$(grep -c "connect $MAC" "$TMP/bluetoothctl.log")" = 3 ] || fail "an absent headset was called $(grep -c "connect $MAC" "$TMP/bluetoothctl.log") times in six passes, not 3"
bt once
[ "$(grep -c "connect $MAC" "$TMP/bluetoothctl.log")" = 4 ] || fail "an absent headset was not called again after a minute"

# The loop stays out while another copy scans or pairs, and a stale flag does not park it.
reset yes no no
sleep 30 &
echo "$!" > "$TMP/run/slotbt.busy"
bt once || fail "once during a pairing exited $?"
[ ! -e "$TMP/bluetoothctl.log" ] || fail "reconnected while a pairing was in progress"
kill "$!"
wait "$!" 2>/dev/null || true
bt once || fail "once after a pairing died exited $?"
grep -q "connect $MAC" "$TMP/bluetoothctl.log" || fail "a stale busy flag parked the loop"

# A search is classic Bluetooth only, and starts from a clean list so that no device keeps
# a Low Energy sighting. Paired headsets are kept.
reset yes yes yes
make_fake bluetoothctl 'case "${1:-}" in '"$READY"' "") cat >> "'"$TMP"'/btctl.stdin";; devices) echo "Device '"$MAC"' Buds"; echo "Device 11:22:33:44:55:66 Stale"; echo "Device 22:22:33:44:55:66 Telly";; info) echo "	Connected: yes"; case "$2" in 22:*) echo "	Icon: video-display";; *) echo "	Icon: audio-headphones";; esac;; esac'
AGS_BT_SCAN_S=0 bt scan > "$TMP/scan.out" || fail "scan exited $?"
grep -qx 'transport bredr' "$TMP/btctl.stdin" || fail "the search was not limited to classic Bluetooth"
grep -qx 'scan on' "$TMP/btctl.stdin" || fail "the search did not start"
grep -q "remove 11:22:33:44:55:66" "$TMP/bluetoothctl.log" || fail "a stale device was kept before the search"
grep -q "remove $MAC" "$TMP/bluetoothctl.log" && fail "the search removed a paired headset"
grep -q "Device $MAC Buds" "$TMP/scan.out" || fail "scan did not list what it found"
grep -q "Telly" "$TMP/scan.out" && fail "scan listed a device that is not an audio device"
grep -q "pairable on" "$TMP/bluetoothctl.log" || fail "the adapter was not made pairable, so pairings would not be saved"

# The in-game shortcut pairs the first unpaired headset the search finds.
reset no yes yes
make_fake bluetoothctl 'case "${1:-}" in '"$READY"' "") cat >/dev/null;; devices) echo "Device '"$MAC"' Buds Pro";; info) echo "	Connected: yes"; echo "	Paired: yes"; echo "	Icon: audio-headset";; esac'
out="$(AGS_BT_SCAN_S=0 bt quickpair)" || fail "quickpair exited $?"
[ "$out" = "Buds Pro" ] || fail "quickpair printed '$out', want the headset name"
grep -q "pair $MAC" "$TMP/bluetoothctl.log" || fail "quickpair did not pair the headset it found"
make_fake bluetoothctl 'case "${1:-}" in '"$READY"' "") cat >/dev/null;; esac'
out="$(AGS_BT_SCAN_S=0 bt quickpair)" || fail "quickpair with nothing around exited $?"
[ "$out" = none ] || fail "quickpair with nothing around printed '$out'"

# A headset the player disconnected is left alone until asked for again.
reset yes yes yes
bt once
bt disconnect "$MAC" || fail "disconnect exited $?"
grep -q "disconnect $MAC" "$TMP/bluetoothctl.log" || fail "disconnect did not disconnect"
[ ! -e "$TMP/run/slotbt.audio" ] || fail "a disconnected headset kept its route"
bt once
[ ! -e "$TMP/run/slotbt.audio" ] || fail "the loop took back a headset the player disconnected"
bt connect "$MAC" || fail "connect exited $?"
[ "$(cat "$TMP/run/slotbt.audio" 2>/dev/null)" = "$MAC" ] || fail "connect did not route the headset again"

# Each call that fails is logged with what bluetoothctl said; the passes without a call are not.
reset yes no no
make_fake bluetoothctl 'case "$1" in '"$READY"' --timeout) echo "Failed to connect: org.bluez.Error.Failed";; info) echo "	Connected: no";; esac'
for n in 1 2 3 4 5; do bt once; done
[ "$(grep -c "reconnect $MAC try . failed: Failed to connect" "$TMP/btaudio.log")" = 3 ] || fail "five passes logged $(grep -c "reconnect $MAC" "$TMP/btaudio.log") failed calls, not 3"
[ ! -e "$TMP/run/slotbt.busy" ] || fail "scan left the busy flag"

# Volume: BlueALSA is asked to leave volume to the headset, and the volume file says
# whether this headset takes it.
reset yes yes yes
bt once
grep -q -- '--a2dp-volume' "$TMP/bluealsa.log" || fail "BlueALSA was not asked for headset volume"
[ ! -e "$TMP/run/slotbt.volume" ] || fail "a headset without absolute volume was given the volume"
make_fake dbus-send "cat <<'END'" "$TRANSPORT" "END"
bt once
[ "$(cat "$TMP/run/slotbt.volume" 2>/dev/null)" = headset ] || fail "a headset with absolute volume was not given the volume"
bt status | grep -q "volume by headset" || fail "status does not say who has the volume"
echo "bluetooth_volume=software" > "$TMP/spam.conf"
bt once
[ ! -e "$TMP/run/slotbt.volume" ] || fail "bluetooth_volume=software was ignored"
rm -f "$TMP/spam.conf"
bt once
bt stop
[ ! -e "$TMP/run/slotbt.volume" ] || fail "stop left the volume file"

# Another headset's transport does not count.
reset yes yes yes
make_fake dbus-send "cat <<'END'" "$(echo "$TRANSPORT" | sed 's/dev_AA_BB/dev_11_BB/')" "END"
bt once
[ ! -e "$TMP/run/slotbt.volume" ] || fail "another headset's volume was taken for this one"

reset yes yes yes
echo "$MAC" > "$TMP/run/slotbt.audio"
bt forget "$MAC" >/dev/null || fail "forget exited $?"
grep -q "remove $MAC" "$TMP/bluetoothctl.log" || fail "forget did not remove the headset"
[ ! -e "$TMP/run/slotbt.audio" ] || fail "a forgotten headset kept its route"

reset yes yes yes
bt once
bt stop || fail "stop exited $?"
[ ! -e "$TMP/run/slotbt.audio" ] || fail "stop left the route"
[ ! -e "$TMP/run/slotbt.hold" ] || fail "stop left the radio held"

reset yes yes yes
bt once
: > "$TMP/slotlink.log"
lines="$(wc -l < "$TMP/btaudio.log")"
bt sleep || fail "sleep exited $?"
[ "$(wc -l < "$TMP/btaudio.log")" = "$lines" ] || fail "the card was written to while going to sleep"
[ ! -e "$TMP/run/slotbt.audio" ] || fail "sleep left the route"
[ ! -e "$TMP/run/slotbt.hold" ] || fail "sleep left the radio held"
grep -q "disconnect $MAC" "$TMP/bluetoothctl.log" || fail "sleep did not disconnect the headset"
grep -q 'stop bluetooth' "$TMP/systemctl.log" || fail "sleep did not stop BlueZ"
grep -qx 'bt down' "$TMP/slotlink.log" || fail "sleep did not hand the radio back to slotlink"
: > "$TMP/slotlink.log"
bt once || fail "once while asleep exited $?"
[ ! -s "$TMP/slotlink.log" ] || fail "the loop woke the radio while asleep"
bt wake || fail "wake exited $?"
grep -q "stopped playing to $MAC" "$TMP/btaudio.log" || fail "what was logged while asleep was lost"
grep -qx 'bt up' "$TMP/slotlink.log" || fail "wake did not bring the radio back"
[ "$(cat "$TMP/run/slotbt.audio" 2>/dev/null)" = "$MAC" ] || fail "wake did not route the headset again"

reset no no no
bt sleep || fail "sleep with nothing paired exited $?"
[ ! -e "$TMP/slotlink.log" ] || fail "sleep touched a radio that btaudio never held"

# Switched off in the menu: the headset is left alone and the services this script
# started come down once.
reset yes yes yes
echo "bluetooth=off" > "$TMP/spam.conf"
echo "$MAC" > "$TMP/run/slotbt.audio"
: > "$TMP/run/slotbt.hold"
bt once || fail "once with Bluetooth switched off exited $?"
[ ! -e "$TMP/slotlink.log" ] || fail "switched off, but the radio was asked for"
[ ! -e "$TMP/run/slotbt.audio" ] || fail "switched off, but a route was left"
[ ! -e "$TMP/run/slotbt.hold" ] || fail "switched off, but the radio stayed held"
grep -q 'stop bluetooth' "$TMP/systemctl.log" || fail "switched off, but BlueZ kept running"
rm -f "$TMP/systemctl.log"
bt once || fail "a second pass while switched off exited $?"
[ ! -e "$TMP/systemctl.log" ] || fail "switched off, but BlueZ was stopped on every pass"
rm -f "$TMP/spam.conf"

# Startup trouble. Each failed step is logged once, then again on the sixth pass, with what
# is needed to tell a missing radio from a missing daemon.
reset yes no no
make_fake slotlink 'exit 1'
echo "attached, no hci0 after 20 checks, rtk_hciattach running at 6.9" > "$TMP/run/slotbt.radio"
echo "Realtek Bluetooth WARN: OP_H5_SYNC Transmission timeout" > "$TMP/run/slotbt.attach"
for n in 1 2 3 4 5; do bt once && fail "pass $n succeeded without a radio"; done
[ "$(grep -c 'start failed at radio' "$TMP/btaudio.log")" = 1 ] || fail "a radio that stays away was logged on every pass"
grep -q 'no hci0 after 20 checks' "$TMP/btaudio.log" || fail "how the attach ended was not logged"
grep -q 'OP_H5_SYNC' "$TMP/btaudio.log" || fail "what rtk_hciattach printed was not logged"
grep -q 'sunxi-wlan: power off' "$TMP/btaudio.log" || fail "the kernel's radio lines were not logged"
grep -q 'unrelated' "$TMP/btaudio.log" && fail "unrelated kernel lines were logged"
bt once && fail "pass 6 succeeded without a radio"
grep -q 'start failed at radio (pass 6' "$TMP/btaudio.log" || fail "a radio still away after a minute was not logged again"
make_fake slotlink
bt once
grep -q 'services ready .* 6 failed passes before' "$TMP/btaudio.log" || fail "the recovery was not logged"
bt once
[ "$(grep -c 'services ready' "$TMP/btaudio.log")" = 1 ] || fail "ready was logged on every pass"

reset yes no no
make_fake systemctl 'exit 1'
bt once && fail "once succeeded without bluetoothd"
grep -q 'start failed at bluetoothd' "$TMP/btaudio.log" || fail "a bluetoothd that did not start was not logged"

# No adapter yet: the quick tries are kept for when there is one.
reset yes no no
make_fake bluetoothctl 'case "$1" in show) echo "No default controller available";; info) echo "	Connected: no";; esac'
for n in 1 2 3 4; do bt once || fail "pass $n without an adapter exited $?"; done
grep -q 'start failed at adapter.*No default controller' "$TMP/btaudio.log" || fail "a missing adapter was not logged"
[ ! -e "$TMP/run/slotbt.tries" ] || fail "tries were used up while there was no adapter"
grep -q "connect $MAC" "$TMP/bluetoothctl.log" && fail "a headset was called without an adapter"
grep -q "reconnect" "$TMP/btaudio.log" && fail "a call that never went out was logged"

# bluetoothctl waits for ever for a bluetoothd that is not there. The loop must not.
reset yes no no
make_fake bluetoothctl 'exec sleep 60'
before="$(date +%s)"
bt once || fail "once with a silent bluetoothd exited $?"
[ "$(($(date +%s) - before))" -lt 30 ] || fail "a silent bluetoothd hung the loop"
grep -q -e 'show exited 124' -e 'show exited 143' "$TMP/btaudio.log" || fail "a silent bluetoothd was not logged"

# The same when it exits cleanly on being stopped, which hides the timeout from its exit code.
reset yes no no
make_fake bluetoothctl 'trap "exit 0" TERM' 'sleep 60 >/dev/null 2>&1 & wait'
before="$(date +%s)"
READY_S=2 bt once || fail "once with a bluetoothd that never answers exited $?"
[ "$(($(date +%s) - before))" -lt 30 ] || fail "a bluetoothd that never answers held the loop"

# With no daemon running the adapter is not asked for: bluetoothctl aborts without D-Bus.
reset no no no
echo 'BASEOS_BUILD=v1.5.5' > "$TMP/release"
bt loop &
loop=$!
n=0
while ! grep -q 'snapshot at start: store' "$TMP/btaudio.log" 2>/dev/null && [ "$n" -lt 50 ]; do sleep 0.1; n=$((n + 1)); done
pkill -P "$loop" 2>/dev/null || true
kill "$loop" 2>/dev/null || true
wait "$loop" 2>/dev/null || true
grep -q '=== boot: BaseOS v1.5.5, Bluetooth on, 0 paired' "$TMP/btaudio.log" || fail "the start of the loop was not logged"
[ ! -e "$TMP/bluetoothctl.log" ] || fail "bluetoothctl was run with no bluetoothd"

bt sideways 2>/dev/null && rc=0 || rc=$?
[ "$rc" = 2 ] || fail "bad verb exited $rc, want 2"

if [ "$FAILS" -gt 0 ]; then
	echo "$FAILS failed"
	exit 1
fi
echo "btaudio ok"
