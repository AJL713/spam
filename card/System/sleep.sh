#!/bin/sh
# Deep sleep for spam. slot runs this when the lid closes (DSOS_SLEEP names it).
#
# slot has already saved the game and turned the screen off. This script waits a moment in
# case the lid reopens, lets btaudio.sh disconnect the headset and power the radio down,
# then suspends to RAM. A clock alarm wakes the device when the lid has been shut for the
# power-off time, and lid.sh then powers it off. If the kernel will not suspend, the script
# exits and slot's own lid timer carries on as before. cardcheck.sh restarts the device if
# the card was swapped or edited in the meantime.
#
# Config/power.conf, every line optional:
#   suspend=off         keep slot's old behaviour, awake with the screen off
#   off_after_min=120   minutes asleep before powering off (default: slot's lid setting)
#   lid_wake=on         let opening the lid wake the device (uses more power asleep)
#
# While slot is still sending or fetching RetroAchievements it keeps the file
# /run/spam-sync.busy, and this script stays awake until the file goes. slot removes it
# when the sync ends, when Wi-Fi does not come up, or after its own time limit; the limit
# here only covers a slot that stopped answering.
set -u

SD="${SLOT_ROOT:-/mnt/sdcard}"
SYS="${AGS_SYS:-$SD/System}"
RUN="${AGS_RUN:-/run}"
PSY="${AGS_PSY:-/sys/class/power_supply/axp2202-battery}"
CONF="${AGS_POWER_CONF:-$SD/Config/power.conf}"
TRACE="${AGS_TRACE:-$SD/Logs/ags-shutdown-trace.log}"
POWER_STATE="${AGS_POWER_STATE:-/sys/power/state}"
RTC="${AGS_RTC:-/sys/class/rtc/rtc0}"
RTCS="${AGS_RTCS:-/sys/class/rtc}"
GRACE="${AGS_SLEEP_GRACE:-10}"
TRIES="${AGS_SLEEP_TRIES:-3}"
RETRY_S="${AGS_SLEEP_RETRY_S:-3}"
# A suspend that returns an error after this long did sleep; the stock kernel does that.
SLEPT_S="${AGS_SLEEP_SLEPT_S:-5}"
# Seconds the lid sensor gets to read open after a wake.
WAKE_LOOKS="${AGS_SLEEP_WAKE_LOOKS:-4}"
ALSACTL="${AGS_ALSACTL:-alsactl}"
SYNC="${AGS_SYNC:-sync}"
SLEEP="${AGS_SLEEP:-sleep}"
BUSY="${AGS_SYNC_BUSY:-$RUN/spam-sync.busy}"
SYNC_MAX="${AGS_SYNC_MAX:-900}"
MIXER="$RUN/slot-sleep.asound"
PIDFILE="$RUN/slot-sleep.pid"

log() {
	echo "$(date +%s) sleep: $*" >> "$TRACE" 2>/dev/null
}

conf() {
	sed -n "s/^$1=//p" "$CONF" 2>/dev/null | tail -1
}

lid_shut() {
	[ "$(cat "$PSY/hallkey" 2>/dev/null)" = 0 ]
}

clock() {
	cat "$RTC/since_epoch" 2>/dev/null || date +%s
}

# There are two clocks: rtc0 is a separate chip, rtc1 (sunxi-rtc) is in the processor. An
# alarm on rtc0 alone once let the device sleep for hours past its power-off time, and
# BaseOS tested its wake alarms on rtc1. So both are set, by seconds from now because they
# may not agree on the time, and the log says which one rang.
set_alarms() {
	alarms=
	for r in "$RTCS"/rtc*; do
		[ -w "$r/wakealarm" ] || continue
		echo 0 > "$r/wakealarm" 2>/dev/null
		echo "+$1" > "$r/wakealarm" 2>/dev/null && alarms="$alarms ${r##*/}"
	done
}

# The kernel empties an alarm once it has rung.
rang() {
	rung=
	for r in $alarms; do
		[ -n "$(cat "$RTCS/$r/wakealarm" 2>/dev/null)" ] || rung="$rung $r"
	done
	echo "${rung:- none}"
}

clear_alarms() {
	for r in "$RTCS"/rtc*; do
		[ -w "$r/wakealarm" ] && echo 0 > "$r/wakealarm" 2>/dev/null
	done
}

before() {
	sh "$SYS/btaudio.sh" sleep > /dev/null 2>&1
	$ALSACTL --file "$MIXER" store > /dev/null 2>&1
	echo 0 > "$PSY/work_led" 2>/dev/null
	echo 0 > "$PSY/lowpwr_led" 2>/dev/null
	$SYNC
}

after() {
	clear_alarms
	# BaseOS sets 16 at boot; put it back in case lid_wake changed it.
	[ -w "$PSY/os_sleep" ] && printf 16 > "$PSY/os_sleep" 2>/dev/null
	[ -f "$MIXER" ] && $ALSACTL --file "$MIXER" restore > /dev/null 2>&1
	sh "$SYS/led.sh" once > /dev/null 2>&1
	sh "$SYS/btaudio.sh" wake > /dev/null 2>&1 &
}

# 0: woke with the lid open. 1: the kernel would not suspend. 2: time to power off.
slumber() {
	tries=0
	while :; do
		left=$(($1 - $(clock)))
		if [ "$left" -le 0 ]; then
			log "time to power off, $((-left))s late"
			return 2
		fi
		if [ -w "$PSY/os_sleep" ]; then
			# 16 is the stock deep standby: POWER wakes, the lid does not.
			if [ "$(conf lid_wake)" = on ]; then
				printf 0 > "$PSY/os_sleep"
			else
				printf 16 > "$PSY/os_sleep"
			fi
		fi
		# With no "woke" line after this one, the device restarted or was turned off asleep.
		log "sleeping, power-off in ${left}s"
		card_hold
		# That can take seconds. Without these two looks, a lid opened in the meantime would
		# be missed, and an alarm due in the meantime would ring before the sleep and be lost.
		if ! lid_shut; then
			slot_go
			log "lid opened just before the sleep, staying awake"
			return 0
		fi
		left=$(($1 - $(clock)))
		if [ "$left" -le 0 ]; then
			slot_go
			continue
		fi
		set_alarms "$left"
		t0="$(clock)"
		echo mem > "$POWER_STATE" 2>/dev/null
		rc=$?
		slept=$(($(clock) - t0))
		card_release
		if [ "$rc" -ne 0 ] && [ "$slept" -le "$SLEPT_S" ]; then
			tries=$((tries + 1))
			[ "$tries" -lt "$TRIES" ] || return 1
			$SLEEP "$RETRY_S"
			continue
		fi
		tries=0
		log "alarms set:${alarms:- none}, rang:$(rang)"
		# Right after a wake the lid sensor can still read shut for a moment. Going by one
		# reading put the device back to sleep a second after POWER woke it, with the game
		# already on screen and playing. So the lid gets a few seconds to read open.
		looks=0
		while lid_shut && [ "$looks" -lt "$WAKE_LOOKS" ]; do
			$SLEEP 1
			looks=$((looks + 1))
		done
		if ! lid_shut; then
			log "woke after ${slept}s, lid open after ${looks}s, staying awake"
			return 0
		fi
		# A press in a pocket or the alarm woke it with the lid shut: go back to sleep.
		log "woke after ${slept}s, lid still shut after ${looks}s, sleeping again"
	done
}

. "$SYS/cardcheck.sh"
# slot must never be left paused, whatever stops this script.
trap slot_go EXIT
trap 'exit 1' HUP INT TERM

# 1: the lid opened while waiting.
wait_for_sync() {
	synced=0
	while [ -e "$BUSY" ] && [ "$synced" -lt "$SYNC_MAX" ]; do
		lid_shut || return 1
		$SLEEP 1
		synced=$((synced + 1))
	done
	[ "$synced" -gt 0 ] && log "stayed awake ${synced}s for RetroAchievements"
	return 0
}

main() {
	[ "$(conf suspend)" = off ] && return 0
	[ -f "$RUN/slotlink.session" ] && return 0
	grep -qw mem "$POWER_STATE" 2>/dev/null || return 0

	old="$(cat "$PIDFILE" 2>/dev/null)"
	[ -n "$old" ] && [ "$old" != "$$" ] && kill -0 "$old" 2>/dev/null && return 0
	echo "$$" > "$PIDFILE"

	waited=0
	while [ "$waited" -lt "$GRACE" ]; do
		lid_shut || return 0
		$SLEEP 1
		waited=$((waited + 1))
	done
	lid_shut || return 0
	wait_for_sync || return 0

	minutes="$(sh "$SYS/lid.sh" minutes)"
	deadline=$(($(clock) + minutes * 60))
	before
	slumber "$deadline"
	result=$?
	after
	case "$result" in
	1) log "the kernel would not suspend, leaving the lid timer to slot" ;;
	2) sh "$SYS/lid.sh" off "$((minutes * 60))" ;;
	esac
	return 0
}

main
rm -f "$PIDFILE"
