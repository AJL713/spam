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
PIDOF="${AGS_PIDOF:-pidof}"
KILLALL="${AGS_KILLALL:-killall}"
STORE="${AGS_BT_STORE:-/var/lib/bluetooth}"
CONF="${AGS_SPAM_CONF:-$SD/Config/spam.conf}"
EVERY="${AGS_BT_EVERY:-10}"
SCAN_S="${AGS_BT_SCAN_S:-15}"
CONNECT_S="${AGS_BT_CONNECT_S:-8}"
ROUTE="$RUN/slotbt.audio"
VOLUME="$RUN/slotbt.volume"
# Holds the process id of a scan or pairing in progress. The loop stays out meanwhile, so
# its reconnect attempts do not talk over the search.
BUSY="$RUN/slotbt.busy"
HOLD="$RUN/slotbt.hold"
# While this file exists the device is going to sleep or asleep, and the loop stays out.
ASLEEP="$RUN/slotbt.asleep"

# What happened and why, for when a headset will not pair or connect: Logs/btaudio.log.
LOG="${AGS_BT_LOG:-$SD/Logs/btaudio.log}"
log() {
	if [ -f "$LOG" ] && [ "$(wc -c < "$LOG")" -gt 65536 ]; then
		mv -f "$LOG" "$LOG.1" 2>/dev/null
	fi
	echo "$(cut -d' ' -f1 /proc/uptime 2>/dev/null) $*" >> "$LOG" 2>/dev/null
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
	: > "$HOLD"
	sh "$SLOTLINK" bt up || return 1
	$SYSTEMCTL start bluetooth >/dev/null 2>&1 || return 1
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
	$BTCTL power on >/dev/null 2>&1 || true
	return 0
}

connected() {
	$BTCTL info "$1" 2>/dev/null | grep -q 'Connected: yes'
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
		log "the radio or its services did not start"
		unroute
		return 1
	fi
	for mac in $macs; do
		if connected "$mac" && playable "$mac"; then
			route_to "$mac"
			return 0
		fi
	done
	unroute
	for mac in $macs; do
		connected "$mac" || $BTCTL --timeout "$CONNECT_S" connect "$mac" >/dev/null 2>&1 || continue
		if playable "$mac"; then
			route_to "$mac"
			return 0
		fi
	done
	return 0
}

scan() {
	claim
	services_up || { release; echo "btaudio: the radio did not start" >&2; return 1; }
	# Classic Bluetooth only. A headset such as AirPods also beacons over Low Energy, and
	# BlueZ pairs over whichever side it saw last: a Low Energy pairing carries no audio and
	# is dropped when the link goes. Devices seen earlier are forgotten first so that none
	# keeps a Low Energy sighting.
	for mac in $($BTCTL devices 2>/dev/null | sed -n 's/^Device \([0-9A-F:]*\) .*/\1/p'); do
		paired | grep -qx "$mac" || $BTCTL remove "$mac" >/dev/null 2>&1
	done
	(
		sleep "${AGS_BT_SETTLE_S:-1}"
		printf 'menu scan\ntransport bredr\nback\nscan on\n'
		sleep "$SCAN_S"
		printf 'scan off\nquit\n'
	) | $BTCTL >/dev/null 2>&1
	release
	log "scan found: $($BTCTL devices 2>&1 | tr '\n' ';')"
	$BTCTL devices
}

pair() {
	is_mac "$1" || { echo "btaudio: '$1' is not a device address like AA:BB:CC:DD:EE:FF" >&2; return 2; }
	claim
	services_up || { release; echo "btaudio: the radio did not start" >&2; return 1; }
	# Pairing takes a few seconds. AirPods drop a link that carries nothing soon after, and
	# the pairing with it, so the wait is kept short and the connect follows at once.
	said="$($BTCTL --timeout "${AGS_BT_PAIR_S:-10}" pair "$1" 2>&1)"
	answer=$?
	log "pair $1 exit $answer: $(echo "$said" | tr '\n' ';')"
	# bluetoothctl exits 0 either way, so BlueZ is asked what came of it.
	if ! $BTCTL info "$1" 2>/dev/null | grep -q 'Paired: yes'; then
		# A refused attempt is removed, or BlueZ would keep the device as if it were known.
		$BTCTL remove "$1" >/dev/null 2>&1
		release
		log "pair $1: not paired"
		echo "btaudio: $1 did not pair. Put it in pairing mode and try again." >&2
		return 1
	fi
	$BTCTL trust "$1" >/dev/null 2>&1 || true
	said="$($BTCTL --timeout "$CONNECT_S" connect "$1" 2>&1)"
	log "connect $1 exit $?: $(echo "$said" | tr '\n' ';')"
	log "saved for $1: $(grep -h -e '^\[' -e '^Trusted' "$STORE"/*/"$1"/info 2>&1 | tr '\n' ' ')"
	release
	once
}

forget() {
	is_mac "$1" || { echo "btaudio: '$1' is not a device address like AA:BB:CC:DD:EE:FF" >&2; return 2; }
	[ "$(cat "$ROUTE" 2>/dev/null)" = "$1" ] && unroute
	log "forget $1"
	$BTCTL remove "$1"
}

stop() {
	unroute
	rm -f "$HOLD"
	$KILLALL bluealsa >/dev/null 2>&1 || true
	$SYSTEMCTL stop bluetooth >/dev/null 2>&1 || true
	return 0
}

# Before deep sleep: stop playing, let the headset go, and power the radio down. The
# headset is told to disconnect so it does not sit waiting on a link that has gone quiet.
nap() {
	: > "$ASLEEP"
	[ -e "$HOLD" ] || return 0
	unroute
	sleep "${AGS_BT_SETTLE_S:-1}"
	for mac in $(paired); do
		connected "$mac" && $BTCTL --timeout 5 disconnect "$mac" >/dev/null 2>&1
	done
	stop
	sh "$SLOTLINK" bt down
	return 0
}

# After deep sleep: the next pass attaches the radio again and reconnects the headset.
wake() {
	rm -f "$ASLEEP"
	once
}

case "${1:-}" in
once) once ;;
sleep) nap ;;
wake) wake ;;
loop)
	while :; do
		once
		sleep "$EVERY"
	done
	;;
scan) scan ;;
pair) pair "${2:-}" ;;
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
	echo "usage: btaudio.sh once|loop|scan|pair ADDRESS|forget ADDRESS|status|stop|sleep|wake" >&2
	exit 2
	;;
esac
