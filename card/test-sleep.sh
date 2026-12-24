#!/bin/sh
set -eu

HERE="$(cd "$(dirname "$0")" && pwd)"
SCRIPT="$HERE/System/sleep.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT HUP INT TERM
FAILS=0

fail() {
	echo "FAIL: $*"
	FAILS=$((FAILS + 1))
}

# The fake clock is a file of seconds. The fake `sleep` moves it on, and so does each
# suspend, by the amount in $TMP/nap (how long the fake kernel stays asleep).
setup() {
	rm -rf "$TMP"/*
	mkdir -p "$TMP/psy" "$TMP/rtc" "$TMP/rtcs/rtc0" "$TMP/rtcs/rtc1" "$TMP/run" "$TMP/sys" "$TMP/bin"
	cp "$HERE/System/cardcheck.sh" "$TMP/sys/"
	echo 1000 > "$TMP/rtc/since_epoch"
	: > "$TMP/rtcs/rtc0/wakealarm"
	: > "$TMP/rtcs/rtc1/wakealarm"
	: > "$TMP/mounts"
	echo 0 > "$TMP/psy/hallkey"
	echo 16 > "$TMP/psy/os_sleep"
	echo "freeze mem" > "$TMP/state"
	: > "$TMP/calls.log"
	cat > "$TMP/bin/sleep" <<-END
		#!/bin/sh
		echo \$((\$(cat "$TMP/rtc/since_epoch") + \$1)) > "$TMP/rtc/since_epoch"
	END
	printf '#!/bin/sh\necho "sync" >> "%s"\n' "$TMP/calls.log" > "$TMP/bin/sync"
	cat > "$TMP/bin/alsactl" <<-END
		#!/bin/sh
		echo "alsactl \$*" >> "$TMP/calls.log"
		[ "\$3" = store ] && : > "\$2"
		exit 0
	END
	for script in btaudio led; do
		printf '#!/bin/sh\necho "%s $*" >> "%s"\n' "$script" "$TMP/calls.log" > "$TMP/sys/$script.sh"
	done
	cat > "$TMP/sys/lid.sh" <<-END
		#!/bin/sh
		case "\$1" in
		minutes) cat "$TMP/minutes" 2>/dev/null || echo 3 ;;
		*) echo "lid \$*" >> "$TMP/calls.log" ;;
		esac
	END
	chmod 755 "$TMP/bin"/*
}

run() {
	AGS_SYS="$TMP/sys" AGS_RUN="$TMP/run" AGS_PSY="$TMP/psy" AGS_POWER_CONF="$TMP/power.conf" \
		AGS_TRACE="$TMP/trace.log" AGS_POWER_STATE="$TMP/state" AGS_RTC="$TMP/rtc" \
		AGS_RTCS="$TMP/rtcs" AGS_MOUNTS="$TMP/mounts" AGS_SLOT_PID=none \
		AGS_ALSACTL="$TMP/bin/alsactl" AGS_SYNC="$TMP/bin/sync" AGS_SLEEP="$TMP/bin/sleep" \
		sh "$SCRIPT"
	# btaudio wake runs in the background.
	n=0
	while [ "$n" -lt 20 ] && grep -q 'btaudio sleep' "$TMP/calls.log" \
		&& ! grep -q 'btaudio wake' "$TMP/calls.log"; do
		sleep 0.1
		n=$((n + 1))
	done
}

# A real file cannot stand in for /sys/power/state, so suspends are seen as the word
# "mem" left in the fake state file.
suspended() {
	[ "$(cat "$TMP/state")" = mem ]
}

setup
echo 1 > "$TMP/psy/hallkey"
run
suspended && fail "suspended with the lid open"
grep -q btaudio "$TMP/calls.log" && fail "touched Bluetooth with the lid open"

setup
echo "suspend=off" > "$TMP/power.conf"
run
suspended && fail "suspended although power.conf turns it off"

setup
: > "$TMP/run/slotlink.session"
run
suspended && fail "suspended during a link session"

setup
echo "freeze" > "$TMP/state"
run
grep -q btaudio "$TMP/calls.log" && fail "prepared for a suspend the kernel does not offer"

# The lid stays shut, so the script sleeps again until the alarm time, then powers off.
setup
run
suspended || fail "did not suspend with the lid shut"
[ "$(cat "$TMP/psy/os_sleep")" = 16 ] || fail "did not ask for deep standby"
grep -q 'btaudio sleep' "$TMP/calls.log" || fail "did not put Bluetooth to sleep first"
grep -q 'alsactl .* store' "$TMP/calls.log" || fail "did not save the mixer"
grep -q 'alsactl .* restore' "$TMP/calls.log" || fail "did not restore the mixer"
grep -q 'btaudio wake' "$TMP/calls.log" || fail "did not wake Bluetooth"
grep -q 'led once' "$TMP/calls.log" || fail "did not put the light back"
grep -qx 'lid off 180' "$TMP/calls.log" || fail "did not power off at the lid time: $(cat "$TMP/calls.log")"
[ "$(cat "$TMP/rtcs/rtc0/wakealarm" "$TMP/rtcs/rtc1/wakealarm" | tr -d '\n')" = 00 ] || fail "left a clock alarm set"
grep -q 'power-off in 180s$' "$TMP/trace.log" && grep -q 'alarms set: rtc0 rtc1, rang: none$' "$TMP/trace.log" || fail "did not set both clocks: $(cat "$TMP/trace.log")"
grep -q 'time to power off, [0-9]*s late' "$TMP/trace.log" || fail "did not log how late the power-off was"
[ ! -e "$TMP/run/slot-sleep.pid" ] || fail "left its pid file"
sed -n '1p' "$TMP/calls.log" | grep -q 'btaudio sleep' || fail "Bluetooth was not the first thing put to sleep"

# POWER wakes it with the lid open, but the sensor reads shut for two more seconds. The
# script must not sleep again.
setup
cat > "$TMP/bin/sleep" <<-END
	#!/bin/sh
	echo \$((\$(cat "$TMP/rtc/since_epoch") + \$1)) > "$TMP/rtc/since_epoch"
	if [ "\$(cat "$TMP/state")" = mem ]; then
		echo x >> "$TMP/looks"
		[ "\$(wc -l < "$TMP/looks")" -ge 2 ] && echo 1 > "$TMP/psy/hallkey"
	fi
	exit 0
END
run
grep -q 'staying awake' "$TMP/trace.log" || fail "a slow lid sensor was not waited for: $(cat "$TMP/trace.log" 2>/dev/null)"
grep -q 'sleeping again' "$TMP/trace.log" && fail "slept again although the lid read open two seconds after the wake"
grep -q 'lid off' "$TMP/calls.log" && fail "powered off after a wake with the lid open"

setup
echo "lid_wake=on" > "$TMP/power.conf"
echo 1 > "$TMP/minutes"
run
grep -qx 'lid off 60' "$TMP/calls.log" || fail "did not use the minutes lid.sh gave"
[ "$(cat "$TMP/psy/os_sleep")" = 16 ] || fail "did not restore deep standby after lid_wake"

# slot is still syncing achievements: stay awake until it says it is done.
setup
: > "$TMP/run/spam-sync.busy"
cat > "$TMP/bin/sleep" <<-END
	#!/bin/sh
	now=\$((\$(cat "$TMP/rtc/since_epoch") + \$1))
	echo "\$now" > "$TMP/rtc/since_epoch"
	[ "\$now" -ge 1040 ] && rm -f "$TMP/run/spam-sync.busy"
	exit 0
END
run
suspended || fail "did not suspend once the sync ended"
grep -q 'stayed awake 30s for RetroAchievements' "$TMP/trace.log" || fail "did not wait for the sync: $(cat "$TMP/trace.log" 2>/dev/null)"

# A sync that never ends must not keep the device awake for ever.
setup
: > "$TMP/run/spam-sync.busy"
AGS_SYNC_MAX=20 run
suspended || fail "a stuck sync kept the device awake"
grep -q 'stayed awake 20s' "$TMP/trace.log" || fail "did not stop waiting at the limit"

# Opening the lid during the wait cancels the sleep.
setup
: > "$TMP/run/spam-sync.busy"
cat > "$TMP/bin/sleep" <<-END
	#!/bin/sh
	now=\$((\$(cat "$TMP/rtc/since_epoch") + \$1))
	echo "\$now" > "$TMP/rtc/since_epoch"
	[ "\$now" -ge 1015 ] && echo 1 > "$TMP/psy/hallkey"
	exit 0
END
run
suspended && fail "suspended although the lid opened during the sync"

# The card check before the sleep takes time. SLOW stands in for it: it runs with the sync
# that comes right before the suspend.
slow() {
	printf '#!/bin/sh\necho sync >> "%s"\n[ "$(grep -c sync "%s")" = 2 ] || exit 0\n%s\n' \
		"$TMP/calls.log" "$TMP/calls.log" "$1" > "$TMP/bin/sync"
}

setup
slow "echo 1 > '$TMP/psy/hallkey'"
run
suspended && fail "slept although the lid opened during the card check"
grep -q 'lid opened just before' "$TMP/trace.log" || fail "did not notice the lid opening during the card check"

# The power-off time passes during the check: an alarm set now would never ring.
setup
slow "echo 1500 > '$TMP/rtc/since_epoch'"
run
suspended && fail "slept with the power-off time already past"
grep -qx 'lid off 180' "$TMP/calls.log" || fail "did not power off when its time passed during the card check"

if [ "$FAILS" -gt 0 ]; then
	echo "$FAILS failed"
	exit 1
fi
echo "sleep ok"
