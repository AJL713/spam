#!/bin/sh
# Bluetooth audio for spam. Keeps a paired headset connected and tells slot where to play.
#
# slot owns the radio: slotlink.sh attaches the controller, and this script only asks it
# to. While a headset is paired, the hold file stops slotlink.sh from powering the radio
# down under the audio link. The route file names the connected headset, and slot's audio
# thread plays to it while the file exists.
set -u

RUN="${AGS_RUN:-/run}"
SD="${SLOT_ROOT:-/mnt/sdcard}"
SLOTLINK="${AGS_SLOTLINK:-$SD/System/slotlink.sh}"
BTCTL="${AGS_BLUETOOTHCTL:-bluetoothctl}"
BLUEALSA="${AGS_BLUEALSA:-bluealsa}"
BLUEALSA_APLAY="${AGS_BLUEALSA_APLAY:-bluealsa-aplay}"
SYSTEMCTL="${AGS_SYSTEMCTL:-systemctl}"
PIDOF="${AGS_PIDOF:-pidof}"
KILLALL="${AGS_KILLALL:-killall}"
STORE="${AGS_BT_STORE:-/var/lib/bluetooth}"
CONF="${AGS_SPAM_CONF:-$SD/Config/spam.conf}"
EVERY="${AGS_BT_EVERY:-10}"
SCAN_S="${AGS_BT_SCAN_S:-15}"
CONNECT_S="${AGS_BT_CONNECT_S:-8}"
ROUTE="$RUN/slotbt.audio"
HOLD="$RUN/slotbt.hold"
# While this file exists the device is going to sleep or asleep, and the loop stays out.
ASLEEP="$RUN/slotbt.asleep"

is_mac() {
	case "$1" in
	[0-9A-F][0-9A-F]:[0-9A-F][0-9A-F]:[0-9A-F][0-9A-F]:[0-9A-F][0-9A-F]:[0-9A-F][0-9A-F]:[0-9A-F][0-9A-F]) return 0 ;;
	esac
	return 1
}

# BlueZ keeps one folder per paired device, so this needs no daemon running.
paired() {
	for d in "$STORE"/*/*/; do
		[ -f "${d}info" ] || continue
		mac="$(basename "$d")"
		is_mac "$mac" && echo "$mac"
	done
}

services_up() {
	: > "$HOLD"
	sh "$SLOTLINK" bt up || return 1
	$SYSTEMCTL start bluetooth >/dev/null 2>&1 || return 1
	if ! $PIDOF bluealsa >/dev/null 2>&1; then
		$BLUEALSA -p a2dp-source >/dev/null 2>&1 &
		sleep "${AGS_BT_SETTLE_S:-1}"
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

route_to() {
	[ -e "$ASLEEP" ] && return 1
	[ "$(cat "$ROUTE" 2>/dev/null)" = "$1" ] && return 0
	echo "$1" > "$ROUTE.tmp" && mv -f "$ROUTE.tmp" "$ROUTE"
}

unroute() {
	rm -f "$ROUTE" "$ROUTE.tmp"
}

# Settings > System > Bluetooth Audio writes bluetooth=off to spam.conf.
enabled() {
	[ "$(sed -n 's/^bluetooth=//p' "$CONF" 2>/dev/null | tail -1)" != off ]
}

once() {
	[ -e "$ASLEEP" ] && return 0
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
	services_up || { echo "btaudio: the radio did not start" >&2; return 1; }
	$BTCTL --timeout "$SCAN_S" scan on >/dev/null 2>&1
	$BTCTL devices
}

pair() {
	is_mac "$1" || { echo "btaudio: '$1' is not a device address like AA:BB:CC:DD:EE:FF" >&2; return 2; }
	services_up || { echo "btaudio: the radio did not start" >&2; return 1; }
	$BTCTL --timeout 20 pair "$1" || return 1
	$BTCTL trust "$1" || return 1
	$BTCTL --timeout "$CONNECT_S" connect "$1" || true
	once
}

forget() {
	is_mac "$1" || { echo "btaudio: '$1' is not a device address like AA:BB:CC:DD:EE:FF" >&2; return 2; }
	[ "$(cat "$ROUTE" 2>/dev/null)" = "$1" ] && unroute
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
status) cat "$ROUTE" 2>/dev/null || echo "no headset connected" ;;
stop) stop ;;
*)
	echo "usage: btaudio.sh once|loop|scan|pair ADDRESS|forget ADDRESS|status|stop|sleep|wake" >&2
	exit 2
	;;
esac
