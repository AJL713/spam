#!/bin/sh
set -u

SD="${SLOT_ROOT:-/mnt/sdcard}"
PSY="${AGS_PSY:-/sys/class/power_supply/axp2202-battery}"
SLOT_STATE="${AGS_SLOT_STATE:-$SD/Config/slot.state}"
POWER_CONF="${AGS_POWER_CONF:-$SD/Config/power.conf}"
TRACE="${AGS_TRACE:-$SD/Logs/ags-shutdown-trace.log}"
CLOSED="${AGS_LID_CLOSED:-/run/slot-lid.closed}"
# slot keeps this file while it stays awake to finish a RetroAchievements sync.
BUSY="${AGS_SYNC_BUSY:-/run/spam-sync.busy}"
UPTIME="${AGS_UPTIME:-/proc/uptime}"
INTERVAL="${AGS_LID_INTERVAL:-5}"
SEEN="${AGS_LID_SEEN:-/run/slot-lid.seen}"
# Checks run every few seconds, so a longer gap between two means the device slept.
GAP="${AGS_LID_GAP:-30}"
GRACE="${AGS_LID_GRACE:-60}"
RMMOD="${AGS_RMMOD:-rmmod}"
SYNC="${AGS_SYNC:-sync}"
POWEROFF="${AGS_POWEROFF:-poweroff}"
SLEEP="${AGS_SLEEP:-sleep}"
WIFI_WAIT="${AGS_WIFI_WAIT:-5}"

now() {
	read -r up _ < "$UPTIME" 2>/dev/null || up=0
	echo "${up%%.*}"
}

# power.conf can ask for longer than slot's menu offers, because deep sleep costs little.
minutes() {
	m="$(sed -n 's/^off_after_min=//p' "$POWER_CONF" 2>/dev/null | tail -1)"
	case "$m" in
	'' | *[!0-9]* | 0) ;;
	*)
		[ "$m" -le 1440 ] && echo "$m" && return
		;;
	esac
	m="$(sed -n 's/^lid_off_min=//p' "$SLOT_STATE" 2>/dev/null | tail -1)"
	case "$m" in
	1 | 3 | 5 | 10 | 15 | 30) echo "$m" ;;
	*) echo 3 ;;
	esac
}

unload_wifi() {
	$RMMOD 8821cs 2>/dev/null &
	waited=0
	while kill -0 $! 2>/dev/null && [ "$waited" -lt "$WIFI_WAIT" ]; do
		$SLEEP 1
		waited=$((waited + 1))
	done
}

power_off() {
	echo "$(date +%s) lid: closed ${1}s and slot has not powered off, powering off" >> "$TRACE" 2>/dev/null
	$SYNC
	unload_wifi
	$SYNC
	$POWEROFF
}

check() {
	if [ "$(cat "$PSY/hallkey" 2>/dev/null)" != 0 ]; then
		rm -f "$CLOSED"
		return 1
	fi
	t="$(now)"
	seen="$(cat "$SEEN" 2>/dev/null)"
	echo "$t" > "$SEEN"
	# The lid time starts when the sync ends. A file older than 20 minutes is a leftover.
	if [ -n "$(find "$BUSY" -mmin -20 2>/dev/null)" ]; then
		echo "$t" > "$CLOSED"
		return 1
	fi
	if [ ! -s "$CLOSED" ]; then
		echo "$t" > "$CLOSED"
		return 1
	fi
	# Only time awake counts. sleep.sh times the sleep itself, and counting it here turned
	# the device off just as it was being woken after a long one.
	if [ -n "$seen" ] && [ $((t - seen)) -gt "$GAP" ]; then
		echo $(($(cat "$CLOSED") + t - seen)) > "$CLOSED"
	fi
	shut=$((t - $(cat "$CLOSED")))
	[ "$shut" -ge $(($(minutes) * 60 + GRACE)) ] || return 1
	rm -f "$CLOSED"
	power_off "$shut"
}

case "${1:-loop}" in
once)
	check || true
	;;
minutes)
	minutes
	;;
off)
	power_off "${2:-0}"
	;;
loop)
	while :; do
		check && exit 0
		sleep "$INTERVAL"
	done
	;;
*)
	echo "usage: lid.sh [once|loop|minutes|off SECONDS]" >&2
	exit 2
	;;
esac
