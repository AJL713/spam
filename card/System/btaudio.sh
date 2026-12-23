#!/bin/sh
# Bluetooth audio for spam. Keeps a paired headset connected and tells slot where to play.
#
# slot owns the radio: slotlink.sh attaches the controller, and this script only asks it
# to. While a headset is paired, the hold file stops slotlink.sh from powering the radio
# down under the audio link. The route file names the connected headset, and slot's audio
# thread plays to it while the file exists. The volume file says "headset" when the headset
# takes its volume over the air, and slot then sends the full signal and moves the headset's
# volume with the volume buttons.
set -u

RUN="${AGS_RUN:-/run}"
SD="${SLOT_ROOT:-/mnt/sdcard}"
SLOTLINK="${AGS_SLOTLINK:-$SD/System/slotlink.sh}"
BTCTL="${AGS_BLUETOOTHCTL:-bluetoothctl}"
BLUEALSA="${AGS_BLUEALSA:-bluealsa}"
BLUEALSA_APLAY="${AGS_BLUEALSA_APLAY:-bluealsa-aplay}"
SYSTEMCTL="${AGS_SYSTEMCTL:-systemctl}"
DBUS_SEND="${AGS_DBUS_SEND:-dbus-send}"
DMESG="${AGS_DMESG:-dmesg}"
TIMEOUT="${AGS_TIMEOUT:-timeout}"
NET="${AGS_NET_SYS:-/sys/class/net}"
BT_SYS="${AGS_BT_SYS:-/sys/class/bluetooth}"
PIDOF="${AGS_PIDOF:-pidof}"
KILLALL="${AGS_KILLALL:-killall}"
STORE="${AGS_BT_STORE:-/var/lib/bluetooth}"
CONF="${AGS_SPAM_CONF:-$SD/Config/spam.conf}"
EVERY="${AGS_BT_EVERY:-10}"
SCAN_S="${AGS_BT_SCAN_S:-15}"
CONNECT_S="${AGS_BT_CONNECT_S:-8}"
# How long bluetoothctl gets to answer a question.
ASK_S="${AGS_BT_ASK_S:-5}"
ROUTE="$RUN/slotbt.audio"
VOLUME="$RUN/slotbt.volume"
# Holds the process id of a scan or pairing in progress. The loop stays out meanwhile, so
# its reconnect attempts do not talk over the search.
BUSY="$RUN/slotbt.busy"
# Counts the passes since a headset last played, to space out the calls to it.
TRIES="$RUN/slotbt.tries"
# Names a headset the player disconnected by hand. The loop leaves it alone until the
# player connects it again or the handheld restarts.
PARKED="$RUN/slotbt.parked"
# Startup trouble: which step failed last (or "ready"), and how many passes in a row have
# failed. They keep a failure that repeats every pass from filling the log.
SAID="$RUN/slotbt.said"
FAILED="$RUN/slotbt.failed"
# slotlink.sh writes these: how its last attach ended, and what rtk_hciattach printed.
RADIO_SAID="$RUN/slotbt.radio"
ATTACH_LOG="$RUN/slotbt.attach"
HOLD="$RUN/slotbt.hold"
# While this file exists the device is going to sleep or asleep, and the loop stays out.
ASLEEP="$RUN/slotbt.asleep"

# What happened and why, for when a headset will not pair or connect: Logs/btaudio.log.
LOG="${AGS_BT_LOG:-$SD/Logs/btaudio.log}"
# While the device sleeps nothing is written to the card, which may be out or being checked:
# the lines wait in RAM until the first one after waking.
HELD="$RUN/slotbt.held"
log() {
	line="$(cut -d' ' -f1 /proc/uptime 2>/dev/null) $*"
	if [ -e "$ASLEEP" ]; then
		echo "$line" >> "$HELD" 2>/dev/null
		return 0
	fi
	if [ -f "$LOG" ] && [ "$(wc -c < "$LOG")" -gt 65536 ]; then
		mv -f "$LOG" "$LOG.1" 2>/dev/null
	fi
	if [ -f "$HELD" ]; then
		cat "$HELD" >> "$LOG" 2>/dev/null
		rm -f "$HELD"
	fi
	echo "$line" >> "$LOG" 2>/dev/null
	return 0
}

# Runs bluetoothctl for at most the given number of seconds. When bluetoothd is not there to
# answer, bluetoothctl waits for it for ever, its own --timeout included, and the loop would
# hang on that one call until the handheld restarts.
btctl() {
	limit="$1"
	shift
	if command -v "$TIMEOUT" >/dev/null 2>&1; then
		"$TIMEOUT" "$limit" "$BTCTL" "$@"
	else
		"$BTCTL" "$@"
	fi
}

up_s() {
	cut -d' ' -f1 /proc/uptime 2>/dev/null
}

# Whole seconds since power-on. The clock is set during startup, so it cannot time a wait.
seconds() {
	s="$(cut -d. -f1 /proc/uptime 2>/dev/null)"
	echo "${s:-$(date +%s)}"
}

running() {
	$PIDOF "$1" >/dev/null 2>&1 && echo up || echo missing
}

# The state of everything between the headset and slot, for a startup that went wrong.
state() {
	echo "radio: $(cat "$RADIO_SAID" 2>/dev/null); hci0 $([ -e "$BT_SYS/hci0" ] && echo present || echo missing) $(radio); wlan0 $([ -e "$NET/wlan0" ] && echo present || echo missing); dbus-daemon $(running dbus-daemon), bluetoothd $(running bluetoothd), bluealsa $(running bluealsa)"
}

# start_failed STEP DETAIL. Logged the first time, and once more after six passes to show
# whether it is still the same a minute later.
start_failed() {
	n="$(cat "$FAILED" 2>/dev/null)"
	n="$((${n:-0} + 1))"
	echo "$n" > "$FAILED"
	[ "$(cat "$SAID" 2>/dev/null)" = "$1" ] && [ "$n" != 6 ] && return 0
	echo "$1" > "$SAID"
	log "start failed at $1 (pass $n, began at $began): $2"
	log "  $(state)"
	log "  attach said: $(tail -n 8 "$ATTACH_LOG" 2>/dev/null | tr '\n' ';')"
	log "  kernel: $($DMESG 2>/dev/null | grep -i -e bluetooth -e 'hci[0-9]' -e btlpm -e rfkill -e sunxi-wlan -e 'baseos: wifi' | tail -n 8 | tr '\n' ';')"
}

# Logged when the services first come up, and again after a failure or a sleep.
start_ready() {
	[ "$(cat "$SAID" 2>/dev/null)" = ready ] && return 0
	log "services ready (began at $began, adapter listed after ${waited}s, $(cat "$FAILED" 2>/dev/null || echo 0) failed passes before): power on: $1; $(state)"
	echo ready > "$SAID"
	rm -f "$FAILED"
}

# Writes what the adapter and the pairing store look like, for a pairing that goes missing:
# the adapter's address (a pairing belongs to one address), whether it is pairable, where
# the store lives, and which sections each saved device has.
snapshot() {
	# Without D-Bus bluetoothctl aborts, which reads like a broken adapter in the log.
	if $PIDOF bluetoothd >/dev/null 2>&1; then
		log "snapshot $1: adapter $(btctl "$ASK_S" show 2>/dev/null | grep -e Controller -e Powered -e Pairable | tr -d '\t' | tr '\n' ';')"
	else
		log "snapshot $1: adapter not asked, bluetoothd is not running"
	fi
	log "snapshot $1: store $(grep -e ' /var ' -e ' /var/lib' -e ' /data ' /proc/mounts 2>/dev/null | cut -d' ' -f1-4 | tr '\n' ';') $(ls -ld "$STORE" /data/bluetooth 2>&1 | tr '\n' ';')"
	for f in "$STORE"/*/*/info; do
		[ -f "$f" ] || continue
		log "snapshot $1: $f $(grep -e '^\[' -e '^Trusted' -e '^Name' "$f" 2>/dev/null | tr '\n' ' ')"
	done
	return 0
}

is_mac() {
	case "$1" in
	[0-9A-F][0-9A-F]:[0-9A-F][0-9A-F]:[0-9A-F][0-9A-F]:[0-9A-F][0-9A-F]:[0-9A-F][0-9A-F]:[0-9A-F][0-9A-F]) return 0 ;;
	esac
	return 1
}

# BlueZ keeps one folder per known device, so this needs no daemon running. pair() trusts
# a headset only after BlueZ reports it paired, so Trusted=true marks the ones that are:
# a pairing that failed leaves a folder without it. (The link key is no use as the mark.
# On the RG SP BlueZ reports "Pairing successful" with no [LinkKey] section in the file.)
paired() {
	for d in "$STORE"/*/*/; do
		grep -q '^Trusted=true' "${d}info" 2>/dev/null || continue
		mac="$(basename "$d")"
		is_mac "$mac" && echo "$mac"
	done
}

services_up() {
	began="$(up_s)"
	READY=no
	: > "$HOLD"
	sh "$SLOTLINK" bt up || { start_failed radio "slotlink.sh bt up exited $?"; return 1; }
	$SYSTEMCTL start bluetooth >/dev/null 2>&1 || { start_failed bluetoothd "systemctl start bluetooth exited $?"; return 1; }
	if ! $PIDOF bluealsa >/dev/null 2>&1; then
		# --a2dp-volume hands volume to the headset instead of scaling the samples. A
		# BlueALSA that does not know the option exits, and is started again without it.
		$BLUEALSA -p a2dp-source --a2dp-volume >/dev/null 2>&1 &
		sleep "${AGS_BT_SETTLE_S:-1}"
		if ! $PIDOF bluealsa >/dev/null 2>&1; then
			$BLUEALSA -p a2dp-source >/dev/null 2>&1 &
			sleep "${AGS_BT_SETTLE_S:-1}"
		fi
	fi
	# Just after boot bluetoothd may not have the adapter yet. bluetoothctl asked too early
	# fails (it has aborted on the device) and the first tries to reach the headset are lost.
	asked="$(seconds)"
	while :; do
		said="$(btctl "$ASK_S" show 2>&1)"
		answer=$?
		case "$said" in *"Controller "*) READY=yes; break ;; esac
		waited=$(($(seconds) - asked))
		[ "$waited" -lt "${AGS_BT_READY_S:-8}" ] || break
		sleep 1
	done
	waited=$(($(seconds) - asked))
	if [ "$READY" = no ]; then
		# 134 means bluetoothctl aborted.
		start_failed adapter "no adapter after ${waited}s, bluetoothctl show exited $answer: $(echo "$said" | head -n 3 | tr '\n' ';')"
	fi
	said="$(btctl "$ASK_S" power on 2>&1 | tail -n 1)"
	[ "$READY" = no ] || start_ready "$said"
	# A pairing made while the adapter is not pairable is never saved: the kernel asks for
	# "no bonding" and BlueZ gets a key it is told not to keep. That is a pairing that works
	# until bluetoothd restarts, at the next deep sleep or power-on.
	btctl "$ASK_S" pairable on >/dev/null 2>&1 || true
	return 0
}

connected() {
	btctl "$((ASK_S * 2))" info "$1" 2>/dev/null | grep -q 'Connected: yes'
}

# The headset can be connected before BlueALSA has an audio stream for it.
playable() {
	$BLUEALSA_APLAY -L 2>/dev/null | grep -q "DEV=$1,PROFILE=a2dp"
}

# BlueZ gives a headset's audio transport a Volume property only when the headset accepts
# absolute volume (AVRCP 1.4 or later). Without it the headset would ignore the buttons.
takes_volume() {
	[ "$(sed -n 's/^bluetooth_volume=//p' "$CONF" 2>/dev/null | tail -1)" = software ] && return 1
	dev="dev_$(echo "$1" | tr : _)"
	$DBUS_SEND --system --print-reply --dest=org.bluez / \
		org.freedesktop.DBus.ObjectManager.GetManagedObjects 2>/dev/null |
		awk -v dev="$dev" '
			$1 == "object" && $2 == "path" { path = $3 }
			$1 == "string" && $2 == "\"Volume\"" && index(path, dev "/") { found = 1 }
			END { exit !found }'
}

route_to() {
	[ -e "$ASLEEP" ] && return 1
	if takes_volume "$1"; then
		[ "$(cat "$VOLUME" 2>/dev/null)" = headset ] || echo headset > "$VOLUME"
	else
		rm -f "$VOLUME"
	fi
	[ "$(cat "$ROUTE" 2>/dev/null)" = "$1" ] && return 0
	log "playing to $1, volume by $(cat "$VOLUME" 2>/dev/null || echo software)"
	echo "$1" > "$ROUTE.tmp" && mv -f "$ROUTE.tmp" "$ROUTE"
}

unroute() {
	[ -e "$ROUTE" ] && log "stopped playing to $(cat "$ROUTE" 2>/dev/null)"
	rm -f "$ROUTE" "$ROUTE.tmp" "$VOLUME"
}

# True while another copy of this script is scanning or pairing.
busy() {
	pid="$(cat "$BUSY" 2>/dev/null)"
	[ -n "$pid" ] && [ "$pid" != "$$" ] && kill -0 "$pid" 2>/dev/null
}

claim() {
	echo "$$" > "$BUSY"
}

release() {
	rm -f "$BUSY"
}

# Settings > System > Bluetooth Audio writes bluetooth=off to spam.conf.
enabled() {
	[ "$(sed -n 's/^bluetooth=//p' "$CONF" 2>/dev/null | tail -1)" != off ]
}

once() {
	# rtk_hciattach repeats itself while a controller does not answer, and this is RAM.
	[ -f "$ATTACH_LOG" ] && [ "$(wc -c < "$ATTACH_LOG")" -gt 65536 ] && : > "$ATTACH_LOG"
	[ -e "$ASLEEP" ] && return 0
	busy && return 0
	if ! enabled; then
		unroute
		# The hold file means this script brought the services up, so it takes them down.
		[ -e "$HOLD" ] && stop
		return 0
	fi
	macs="$(paired)"
	if [ -z "$macs" ]; then
		unroute
		rm -f "$HOLD"
		return 0
	fi
	if ! services_up; then
		unroute
		return 1
	fi
	parked="$(cat "$PARKED" 2>/dev/null)"
	for mac in $macs; do
		[ "$mac" = "$parked" ] && continue
		if connected "$mac" && playable "$mac"; then
			rm -f "$TRIES"
			route_to "$mac"
			return 0
		fi
	done
	unroute
	# Without an adapter no call can go out, and one that cannot must not use up a quick try.
	[ "$READY" = yes ] || return 0
	# Calling a headset that does not answer keeps the radio busy for seconds: a headset
	# that calls in, or a connect by hand, then finds it engaged. So three tries in a row,
	# then one a minute.
	tries="$(cat "$TRIES" 2>/dev/null)"
	tries="${tries:-0}"
	echo "$((tries + 1))" > "$TRIES"
	[ "$tries" -lt 3 ] || [ "$((tries % 6))" -eq 0 ] || return 0
	for mac in $macs; do
		[ "$mac" = "$parked" ] && continue
		if ! connected "$mac"; then
			said="$(btctl "$((CONNECT_S + 5))" --timeout "$CONNECT_S" connect "$mac" 2>&1 | grep -v -e '^\[' -e '^Attempting' | tr '\n' ';')"
			connected "$mac" || { log "reconnect $mac try $tries failed: $said $(radio)"; continue; }
		elif ! playable "$mac"; then
			# The headset called in: the link is up but nobody has opened the audio.
			said="$(btctl "$((CONNECT_S + 5))" --timeout "$CONNECT_S" connect "$mac" 2>&1 | grep -v -e '^\[' -e '^Attempting' | tr '\n' ';')"
			log "headset $mac called in, audio asked for: $said"
		fi
		if playable "$mac"; then
			route_to "$mac"
			return 0
		fi
	done
	return 0
}

# One line on the radio for a failed call: whether it is up and listening for a headset
# that calls in (PSCAN). Empty where hciconfig is missing.
radio() {
	${AGS_HCICONFIG:-hciconfig} hci0 2>/dev/null | grep -e 'UP' -e 'DOWN' -e 'PSCAN' | tr -d '\t' | tr '\n' ' '
}

scan() {
	claim
	services_up || { release; echo "btaudio: the radio did not start" >&2; return 1; }
	# Classic Bluetooth only. A headset such as AirPods also beacons over Low Energy, and
	# BlueZ pairs over whichever side it saw last: a Low Energy pairing carries no audio and
	# is dropped when the link goes. Devices seen earlier are forgotten first so that none
	# keeps a Low Energy sighting.
	for mac in $(btctl "$ASK_S" devices 2>/dev/null | sed -n 's/^Device \([0-9A-F:]*\) .*/\1/p'); do
		paired | grep -qx "$mac" || btctl "$ASK_S" remove "$mac" >/dev/null 2>&1
	done
	(
		sleep "${AGS_BT_SETTLE_S:-1}"
		printf 'menu scan\ntransport bredr\nback\nscan on\n'
		sleep "$SCAN_S"
		printf 'scan off\nquit\n'
	) | btctl "$((SCAN_S + 15))" >/dev/null 2>&1
	release
	# Only audio devices are offered: BlueZ gives headphones, headsets and speakers an
	# audio icon from the class they report. That leaves out televisions, phones, and
	# devices whose names the menu cannot draw.
	btctl "$ASK_S" devices 2>/dev/null | while read -r word mac name; do
		[ "$word" = Device ] && is_mac "$mac" || continue
		icon="$(btctl "$((ASK_S * 2))" info "$mac" 2>/dev/null | sed -n 's/^[[:space:]]*Icon: //p')"
		log "scan saw $mac ${icon:-no-icon} $name"
		case "$icon" in audio-*) echo "Device $mac $name" ;; esac
	done
}

# Search, then pair the first headset found that is not paired yet. For the in-game menu,
# which has no room for a list. Prints the headset's name, or "none" when nothing was found.
quickpair() {
	found="$(scan)" || return 1
	known="$(paired)"
	echo "$found" | while read -r word mac name; do
		[ "$word" = Device ] || continue
		echo "$known" | grep -qx "$mac" && continue
		echo "$mac $name"
		break
	done > "$RUN/slotbt.pick"
	read -r mac name < "$RUN/slotbt.pick" || true
	rm -f "$RUN/slotbt.pick"
	[ -n "${mac:-}" ] || { echo none; return 0; }
	pair "$mac" >/dev/null || return 1
	echo "$name"
}

# The player asks for a paired headset by hand.
link() {
	is_mac "$1" || return 2
	rm -f "$PARKED"
	claim
	services_up || { release; return 1; }
	# The loop may be in the middle of its own call, which BlueZ reports as busy.
	for n in 1 2 3 4; do
		said="$(btctl "$((CONNECT_S + 5))" --timeout "$CONNECT_S" connect "$1" 2>&1 | grep -v -e '^\[' -e '^Attempting' | tr '\n' ';')"
		log "connect $1 by hand: $said"
		case "$said" in
		*InProgress* | *busy*) sleep "${AGS_BT_BUSY_S:-3}" ;;
		*page-timeout*)
			# No answer. A short search gives the radio the headset's timing, which
			# a call after a restart does not have, and the call is made once more.
			[ "$n" = 1 ] || break
			log "radio: $(radio)"
			{ printf 'menu scan\ntransport bredr\nback\nscan on\n'; sleep "${AGS_BT_NUDGE_S:-5}"; printf 'scan off\nquit\n'; } | btctl 20 >/dev/null 2>&1
			;;
		*) break ;;
		esac
	done
	rm -f "$TRIES"
	release
	once
	connected "$1"
}

# The player sends sound back to the speaker. The headset stays paired.
unlink() {
	is_mac "$1" || return 2
	echo "$1" > "$PARKED"
	[ "$(cat "$ROUTE" 2>/dev/null)" = "$1" ] && unroute
	sleep "${AGS_BT_SETTLE_S:-1}"
	btctl 10 --timeout 5 disconnect "$1" >/dev/null 2>&1
	log "disconnect $1 by hand"
	return 0
}

pair() {
	is_mac "$1" || { echo "btaudio: '$1' is not a device address like AA:BB:CC:DD:EE:FF" >&2; return 2; }
	claim
	services_up || { release; echo "btaudio: the radio did not start" >&2; return 1; }
	# Pairing takes a few seconds. AirPods drop a link that carries nothing soon after, and
	# the pairing with it, so the wait is kept short and the connect follows at once.
	said="$(btctl "$((${AGS_BT_PAIR_S:-10} + 5))" --timeout "${AGS_BT_PAIR_S:-10}" pair "$1" 2>&1)"
	answer=$?
	log "pair $1 ($(btctl "$ASK_S" show 2>/dev/null | grep -e Pairable -e Powered | tr -d '\t' | tr '\n' ' ')): $(echo "$said" | grep -v '^\[DEL\]' | tr '\n' ';')"
	# bluetoothctl exits 0 either way, so BlueZ is asked what came of it.
	if ! btctl "$((ASK_S * 2))" info "$1" 2>/dev/null | grep -q 'Paired: yes'; then
		# A refused attempt is removed, or BlueZ would keep the device as if it were known.
		btctl "$ASK_S" remove "$1" >/dev/null 2>&1
		release
		log "pair $1: not paired"
		echo "btaudio: $1 did not pair. Put it in pairing mode and try again." >&2
		return 1
	fi
	rm -f "$PARKED"
	btctl "$ASK_S" trust "$1" >/dev/null 2>&1 || true
	said="$(btctl "$((CONNECT_S + 5))" --timeout "$CONNECT_S" connect "$1" 2>&1)"
	log "connect $1 exit $?: $(echo "$said" | tr '\n' ';')"
	log "saved for $1: $(grep -h -e '^\[' -e '^Trusted' "$STORE"/*/"$1"/info 2>&1 | tr '\n' ' '), $(btctl "$((ASK_S * 2))" info "$1" 2>/dev/null | grep -e Paired -e Bonded -e Connected | tr -d '\t' | tr '\n' ' ')"
	snapshot "after pairing"
	release
	once
}

forget() {
	is_mac "$1" || { echo "btaudio: '$1' is not a device address like AA:BB:CC:DD:EE:FF" >&2; return 2; }
	[ "$(cat "$ROUTE" 2>/dev/null)" = "$1" ] && unroute
	[ "$(cat "$PARKED" 2>/dev/null)" = "$1" ] && rm -f "$PARKED"
	log "forget $1"
	btctl "$ASK_S" remove "$1"
}

stop() {
	unroute
	rm -f "$HOLD"
	$KILLALL bluealsa >/dev/null 2>&1 || true
	$SYSTEMCTL stop bluetooth >/dev/null 2>&1 || true
	rm -f "$SAID" "$FAILED"
	return 0
}

# Before deep sleep: stop playing, let the headset go, and power the radio down. The
# headset is told to disconnect so it does not sit waiting on a link that has gone quiet.
nap() {
	: > "$ASLEEP"
	[ -e "$HOLD" ] || return 0
	unroute
	# slot looks at the route once a second: it has to let go of the headset before
	# BlueALSA stops under it.
	sleep "${AGS_BT_LETGO_S:-2}"
	for mac in $(paired); do
		connected "$mac" && btctl 10 --timeout 5 disconnect "$mac" >/dev/null 2>&1
	done
	stop
	sh "$SLOTLINK" bt down
	return 0
}

# After deep sleep: the next pass attaches the radio again and reconnects the headset.
wake() {
	rm -f "$ASLEEP" "$TRIES"
	once
	snapshot "after wake"
}

case "${1:-}" in
once) once ;;
sleep) nap ;;
wake) wake ;;
loop)
	log "=== boot: $(sed -n 's/^BASEOS_BUILD=/BaseOS /p' "${AGS_RELEASE:-/etc/baseos-release}" 2>/dev/null), Bluetooth $(enabled && echo on || echo off), $(paired | wc -l) paired"
	once
	snapshot "at start"
	while :; do
		once
		sleep "$EVERY"
	done
	;;
scan) scan ;;
pair) pair "${2:-}" ;;
quickpair) quickpair ;;
connect) link "${2:-}" ;;
disconnect) unlink "${2:-}" ;;
forget) forget "${2:-}" ;;
status)
	for mac in $(paired); do echo "paired $mac"; done
	if [ -s "$ROUTE" ]; then
		echo "playing to $(cat "$ROUTE"), volume by $(cat "$VOLUME" 2>/dev/null || echo software)"
	else
		echo "no headset connected"
	fi
	;;
stop) stop ;;
*)
	echo "usage: btaudio.sh once|loop|scan|pair ADDRESS|quickpair|connect ADDRESS|disconnect ADDRESS|forget ADDRESS|status|stop|sleep|wake" >&2
	exit 2
	;;
esac
