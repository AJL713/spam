#!/bin/sh
# Records what the Bluetooth link was doing when a headset's sound was lost.
#
# btaudio.sh logs what it asks for, but a headset can go silent while everything still says
# "playing". So while a headset plays, this script notes the state of the link every few
# seconds in RAM. The last minute goes to Logs/btwatch.log when the headset stops being
# played to (by hand, by the setting or by itself) or when no sound leaves the radio.
#
# It only looks. The numbers come from the kernel's counters and from BlueZ, so no command
# goes to the radio or the headset, and it never starts, stops or repairs anything.
#
# How to read a line:
#   12345.6 state=active connected=1 volume=80 sent=310 got=9120 errors=0 wifi=down load=0.52
#   sent    Bluetooth audio and control packets sent since the line before. With sound
#           playing this is in the hundreds. The radio only takes more once the headset has
#           confirmed earlier ones, so a number that stays up means the headset is getting
#           them, and one near 0 means the sound stopped on this side or the link is dead.
#   got     bytes from the radio since the line before
#   errors  radio errors since power-on
#   state   BlueZ's word for the audio stream: active, idle or pending
#   connected  how many devices are connected: 2 means two headsets at once
set -u

RUN="${AGS_RUN:-/run}"
SD="${SLOT_ROOT:-/mnt/sdcard}"
CONF="${AGS_SPAM_CONF:-$SD/Config/spam.conf}"
STORE="${AGS_BT_STORE:-/var/lib/bluetooth}"
LOG="${AGS_BTWATCH_LOG:-$SD/Logs/btwatch.log}"
DBUS_SEND="${AGS_DBUS_SEND:-dbus-send}"
HCICONFIG="${AGS_HCICONFIG:-hciconfig}"
NET="${AGS_NET_SYS:-/sys/class/net}"
UPTIME="${AGS_UPTIME:-/proc/uptime}"
LOADAVG="${AGS_LOADAVG:-/proc/loadavg}"
SLEEP="${AGS_SLEEP:-sleep}"
EVERY="${AGS_BTWATCH_EVERY:-5}"
# Lines kept: a minute at one every five seconds.
KEEP=12
# Fewer packets than this between two lines is no sound. Playing sends hundreds.
QUIET=10
# Looks further apart than this many seconds mean the device slept in between: the time since
# power-on goes on counting during a sleep, and this script does not.
GAP=$((EVERY + 7))
# The shortest time in seconds between two recordings of silence.
APART=60

# btaudio.sh writes these: the headset being played to, one disconnected by hand, and the
# mark that the device is going to sleep.
ROUTE="$RUN/slotbt.audio"
PARKED="$RUN/slotbt.parked"
ASLEEP="$RUN/slotbt.asleep"

TRAIL="$RUN/slotbt.trail"
MARK="$RUN/slotbt.watched"
COST="$RUN/slotbt.watchcost"

mac=
flat=0
silent=
saved=
heard=
looked=

up() {
	read -r now _ < "$UPTIME" 2>/dev/null || now=0
}

# The end of an address is enough to tell two headsets apart in a log that gets shared.
short() {
	echo "..${1#??:??:??:??:}"
}

# Lines on stdin go to the card. While the device sleeps nothing may be written to it.
save() {
	[ -e "$ASLEEP" ] && return 0
	if [ -f "$LOG" ] && [ "$(wc -c < "$LOG")" -gt 65536 ]; then
		mv -f "$LOG" "$LOG.1" 2>/dev/null
	fi
	cat >> "$LOG" 2>/dev/null
	return 0
}

note() {
	up
	echo "$now $(date '+%F %T') $*"
}

# What happened, the last minute, and the processor time this script has used so far.
record() {
	# Outside the braces: they run in a subshell, which would count only its own time.
	times > "$COST" 2>/dev/null
	{
		note "$*"
		[ -f "$TRAIL" ] && tail -n "$KEEP" "$TRAIL" | sed 's/^/  /'
		echo "  processor time used by this recorder (itself, then what it ran): $(tr '\n' ' ' < "$COST")"
	} | save
}

# Sets state, volume and connected from one question to BlueZ.
ask_bluez() {
	state='?' volume='?' connected='?'
	answer="$($DBUS_SEND --system --print-reply --reply-timeout=2000 --dest=org.bluez / \
		org.freedesktop.DBus.ObjectManager.GetManagedObjects 2>/dev/null |
		awk -v dev="dev_$(echo "$1" | tr : _)/" '
			$1 == "object" && $2 == "path" { path = $3; next }
			$1 == "string" { key = $2; next }
			$1 != "variant" { next }
			key == "\"Connected\"" && $3 == "true" { on[path] = 1 }
			key == "\"State\"" && index(path, dev) { gsub(/"/, "", $3); state = $3 }
			key == "\"Volume\"" && index(path, dev) { volume = $3 }
			{ key = "" }
			END {
				if (path == "") exit
				n = 0
				for (p in on) n++
				print (state == "" ? "none" : state), (volume == "" ? "none" : volume), n
			}')"
	[ -n "$answer" ] && read -r state volume connected <<END
$answer
END
}

# Sets tx, rx and errors from the kernel's counters for the radio.
count() {
	tx= rx= errors='?'
	answer="$($HCICONFIG hci0 2>/dev/null | awk '
		{ e = $0; sub(/.*errors:/, "", e) }
		$1 == "RX" { sub(/bytes:/, "", $2); rx = $2; bad += e }
		$1 == "TX" { sub(/acl:/, "", $3); tx = $3; bad += e }
		END { if (tx != "" && rx != "") print tx, rx, bad }')"
	[ -n "$answer" ] && read -r tx rx errors <<END
$answer
END
}

# The change since the last line, or "?" when there is none to compare with. The counters
# start again from 0 when the radio restarts.
since() {
	if [ -n "$1" ] && [ -n "$2" ] && [ "$1" -ge "$2" ]; then
		echo $(($1 - $2))
	else
		echo '?'
	fi
}

sample() {
	ask_bluez "$mac"
	count
	sent="$(since "$tx" "$last_tx")"
	got="$(since "$rx" "$last_rx")"
	last_tx="$tx" last_rx="$rx"
	wifi=absent
	[ -e "$NET/wlan0" ] && read -r wifi < "$NET/wlan0/operstate" 2>/dev/null
	read -r load _ < "$LOADAVG" 2>/dev/null || load='?'
	up
	echo "$now state=$state connected=$connected volume=$volume sent=$sent got=$got errors=$errors wifi=$wifi load=$load" >> "$TRAIL"
	lines=$((lines + 1))
	if [ "$lines" -gt $((KEEP * 4)) ]; then
		tail -n "$KEEP" "$TRAIL" > "$TRAIL.tmp" && mv -f "$TRAIL.tmp" "$TRAIL"
		lines="$KEEP"
	fi
}

# Two quiet lines in a row are silence. It is recorded once, and again when it ends. Only
# after sound was seen leaving: a radio driver that does not count packets always shows 0.
judge() {
	[ "$sent" = '?' ] && return 0
	if [ "$sent" -ge "$QUIET" ]; then
		[ -n "$silent" ] && note "sound is leaving the radio again after $((${now%%.*} - silent))s" | save
		heard=yes
		flat=0
		silent=
		return 0
	fi
	[ -n "$heard" ] || return 0
	flat=$((flat + 1))
	[ "$flat" -eq 2 ] || return 0
	silent="${now%%.*}"
	if [ -n "$saved" ] && [ $((silent - saved)) -lt "$APART" ]; then
		note "no sound leaving the radio to $(short "$mac") again" | save
		return 0
	fi
	saved="$silent"
	record "no sound leaving the radio to $(short "$mac"), which is still being played to"
}

begin() {
	mac="$1"
	flat=0
	silent=
	heard=
	last_tx=
	last_rx=
	lines=0
	: > "$TRAIL"
	: > "$MARK"
	note "watching $(short "$mac")" | save
}

# btaudio.sh trusts a headset when it pairs it, and forgetting one removes its file.
known() {
	grep -q '^Trusted=true' "$STORE"/*/"$mac"/info 2>/dev/null
}

why() {
	if [ "$(cat "$PARKED" 2>/dev/null)" = "$mac" ]; then
		echo "disconnected by hand"
	elif [ "$(sed -n 's/^bluetooth=//p' "$CONF" 2>/dev/null | tail -1)" = off ]; then
		echo "Bluetooth Audio turned off"
	elif ! known; then
		echo "forgotten in the Headsets list"
	elif [ -n "$to" ] && [ "$to" != "$mac" ]; then
		echo "left, the sound moved to $(short "$to")"
	elif [ -n "$to" ]; then
		echo "stopped and started again within a few seconds"
	else
		echo "lost, nobody asked for it"
	fi
}

finish() {
	record "$(short "$mac") $(why)"
	mac=
	saved=
	rm -f "$TRAIL"
}

once() {
	up
	gap=$((${now%%.*} - ${looked:-${now%%.*}}))
	looked="${now%%.*}"
	# Sleep disconnects the headset on purpose. A short one can begin and end between two
	# looks, and only the gap in time shows it.
	if [ -e "$ASLEEP" ] || [ "$gap" -gt "$GAP" ]; then
		mac=
		rm -f "$TRAIL"
	fi
	# The card is off limits until the wake.
	[ -e "$ASLEEP" ] && return 0
	to=
	[ -s "$ROUTE" ] && read -r to < "$ROUTE"
	# A quick off and on between two looks leaves the same address in a newer file.
	if [ -n "$mac" ] && { [ "$to" != "$mac" ] || [ "$ROUTE" -nt "$MARK" ]; }; then
		finish
	fi
	[ -n "$to" ] || return 0
	[ -n "$mac" ] || begin "$to"
	sample
	judge
}

case "${1:-}" in
loop)
	while :; do
		once
		$SLEEP "$EVERY"
	done
	;;
*)
	echo "usage: btwatch.sh loop" >&2
	exit 2
	;;
esac
