#!/bin/sh
# Swaps, edits and pulls a pretend card while sleep.sh "sleeps", and checks that the device
# restarts without letting slot write. The card is an image file and slot is a stand-in.
set -eu

HERE="$(cd "$(dirname "$0")" && pwd)"
TMP="$(mktemp -d)"
FAKE=
trap '[ -z "$FAKE" ] || kill -KILL "$FAKE" 2>/dev/null; rm -rf "$TMP"' EXIT HUP INT TERM
FAILS=0

fail() {
	echo "FAIL: $CASE: $*"
	sed 's/^/    /' "$TMP/trace.log" 2>/dev/null || true
	FAILS=$((FAILS + 1))
}

# poke OFFSET BYTES: write printf escapes into the card.
poke() {
	printf "$2" | dd of="$TMP/card" bs=1 seek="$1" conv=notrunc 2>/dev/null
}

blank() {
	dd if=/dev/zero of="$TMP/card" bs=1024 count=256 2>/dev/null
}

# 512-byte sectors, 2 per cluster, 8 reserved, two FATs of 16 sectors, top folder in cluster 2.
# FAT at 4096, second FAT at 12288, clusters from 20480.
fat32() {
	blank
	poke 11 '\000\002\002\010\000\002'
	poke 36 '\020\000\000\000'
	poke 44 '\002\000\000\000'
	poke 510 '\125\252'
}

# FAT at 4096, second FAT at 12288, top folder (512 entries) at 20480.
fat16() {
	blank
	poke 11 '\000\002\002\010\000\002\000\002'
	poke 22 '\020\000'
	poke 510 '\125\252'
}

# FAT at sector 16, 8 long. Clusters from sector 64 (32768), 1024 bytes each, 200 of them.
# The map of used clusters is cluster 2, the top folder cluster 5 (35840).
exfat() {
	blank
	poke 3 'EXFAT   '
	poke 80 '\020\000\000\000\010\000\000\000\100\000\000\000\310\000\000\000\005\000\000\000'
	poke 108 '\011\001'
	poke 510 '\125\252'
}

setup() {
	CASE="$1"
	rm -rf "$TMP"/*
	mkdir -p "$TMP/psy" "$TMP/rtc" "$TMP/rtcs/rtc1" "$TMP/run" "$TMP/sys" "$TMP/bin" \
		"$TMP/block/mmcblk0/device"
	cp "$HERE/System/cardcheck.sh" "$TMP/sys/"
	"$2"
	ln -s "$TMP/card" "$TMP/mmcblk0p7"
	echo "$TMP/mmcblk0p7 $TMP/sd vfat rw 0 0" > "$TMP/mounts"
	echo cid-one > "$TMP/block/mmcblk0/device/cid"
	echo 1000 > "$TMP/rtc/since_epoch"
	: > "$TMP/rtcs/rtc1/wakealarm"
	echo 0 > "$TMP/psy/hallkey"
	: > "$TMP/calls.log"
	for script in btaudio led; do
		echo ':' > "$TMP/sys/$script.sh"
	done
	echo 'case "$1" in minutes) echo 3 ;; esac' > "$TMP/sys/lid.sh"
	cat > "$TMP/bin/sleep" <<-END
		#!/bin/sh
		echo \$((\$(cat "$TMP/rtc/since_epoch") + \$1)) > "$TMP/rtc/since_epoch"
	END
	printf '#!/bin/sh\necho sync >> "%s"\n' "$TMP/calls.log" > "$TMP/bin/sync"
	printf '#!/bin/sh\n/bin/sleep 0.2\necho "restart, slot $(cut -d" " -f3 /proc/$(cat "%s/slot.pid")/stat)" >> "%s"\n' \
		"$TMP" "$TMP/calls.log" > "$TMP/bin/restart"
	printf '#!/bin/sh\nexit 0\n' > "$TMP/bin/alsactl"
	printf '#!/bin/sh\necho "rmmod $*, sysrq $(cat "%s/sysrq")" >> "%s"\n' "$TMP" "$TMP/calls.log" > "$TMP/bin/rmmod"
	chmod 755 "$TMP/bin"/*
	# A process whose command line ends in /slot, as the real one's does.
	mkdir "$TMP/app"
	echo 'while :; do sleep 1; done' > "$TMP/app/slot"
	sh "$TMP/app/slot" &
	FAKE=$!
	echo "$FAKE" > "$TMP/slot.pid"
}

# run COMMAND: go to sleep, and do COMMAND to the card while asleep. The first thing
# sleep.sh does after a wake is read the clock, so the stand-in `cat` does COMMAND then, once,
# and opens the lid. What happens after that is what the real device would do.
run() {
	echo "freeze mem" > "$TMP/state"
	echo "$1" > "$TMP/while-asleep"
	cat > "$TMP/bin/cat" <<-END
		#!/bin/sh
		if [ "\$1" = "$TMP/rtc/since_epoch" ] && [ -e "$TMP/while-asleep" ] \\
			&& [ "\$(/bin/cat "$TMP/state")" = mem ]; then
			mv "$TMP/while-asleep" "$TMP/did"
			cut -d' ' -f3 "/proc/$FAKE/stat" > "$TMP/slot-asleep"
			tail -1 "$TMP/calls.log" > "$TMP/last-call"
			echo 1 > "$TMP/psy/hallkey"
			cd "$TMP" && sh ./did
		fi
		exec /bin/cat "\$@"
	END
	chmod 755 "$TMP/bin/cat"
	PATH="$TMP/bin:$PATH" AGS_SYS="$TMP/sys" AGS_RUN="$TMP/run" AGS_PSY="$TMP/psy" \
		AGS_POWER_CONF="$TMP/power.conf" AGS_TRACE="$TMP/trace.log" \
		AGS_POWER_STATE="$TMP/state" AGS_RTC="$TMP/rtc" AGS_RTCS="$TMP/rtcs" \
		AGS_ALSACTL="$TMP/bin/alsactl" AGS_SYNC="$TMP/bin/sync" AGS_SLEEP="$TMP/bin/sleep" \
		AGS_MOUNTS="$TMP/mounts" AGS_BLOCK="$TMP/block" AGS_SLOT_PID="$FAKE" \
		AGS_SYSRQ="$TMP/sysrq" AGS_RMMOD="$TMP/bin/rmmod" AGS_RESTART="$TMP/bin/restart" \
		AGS_DIRECT=iflag=skip_bytes,count_bytes SLOT_ROOT="$TMP/sd" \
		sh "$HERE/System/sleep.sh" || true
	[ -e "$TMP/did" ] || fail "never went to sleep"
	slot_now="$(cut -d' ' -f3 "/proc/$FAKE/stat")"
	kill -KILL "$FAKE" 2>/dev/null
	wait "$FAKE" 2>/dev/null || true
	FAKE=
	[ "$(cat "$TMP/slot-asleep")" = T ] || fail "slot was not paused during the sleep"
	[ "$(cat "$TMP/last-call")" = sync ] || fail "did not write everything out before the sleep"
}

same() {
	grep -q restart "$TMP/calls.log" && fail "restarted"
	[ "$slot_now" != T ] || fail "left slot paused"
	grep -q "$1" "$TMP/trace.log" || fail "no '$1' in the log"
}

# Nothing may reach the card after the wake: slot still paused, no sync, no log line.
changed() {
	[ "$(tail -1 "$TMP/calls.log")" = "restart, slot T" ] \
		|| fail "did not restart with slot paused: $(tail -1 "$TMP/calls.log")"
	[ "$(grep -c restart "$TMP/calls.log")" = 1 ] || fail "restarted more than once"
	grep -qx 'rmmod 8821cs, sysrq b' "$TMP/calls.log" \
		|| fail "did not restart at once first, then unload WiFi for the second try"
	[ "$slot_now" = T ] || fail "let slot run again on a changed card"
	tail -1 "$TMP/trace.log" | grep -q 'sleeping, power-off in' || fail "wrote to a changed card"
}

for fs in fat32 fat16 exfat; do
	setup "$fs untouched" "$fs"
	run :
	same 'card unchanged, checked in'

	setup "$fs FAT edited" "$fs"
	run 'printf x | dd of=card bs=1 seek=8200 conv=notrunc 2>/dev/null'
	changed

	setup "$fs mark in the first sectors" "$fs"
	run 'printf "\\001" | dd of=card bs=1 seek=65 conv=notrunc 2>/dev/null'
	changed

	setup "$fs another card" "$fs"
	run 'tr "\\000" "\\001" < card > other; mv other card'
	changed

	setup "$fs card missing" "$fs"
	run 'rm card'
	changed
done

setup "fat32 top folder edited" fat32
run 'printf x | dd of=card bs=1 seek=20490 conv=notrunc 2>/dev/null'
changed

setup "fat16 top folder edited" fat16
run 'printf x | dd of=card bs=1 seek=36000 conv=notrunc 2>/dev/null'
changed

setup "exfat used clusters edited" exfat
run 'printf x | dd of=card bs=1 seek=32770 conv=notrunc 2>/dev/null'
changed

setup "exfat top folder edited" exfat
run 'printf x | dd of=card bs=1 seek=35850 conv=notrunc 2>/dev/null'
changed

setup "same files, another card's ID" fat32
run 'echo cid-two > block/mmcblk0/device/cid'
changed

# The card answers late: that is not a swap.
setup "slow card" fat32
cat > "$TMP/bin/sleep" <<-END
	#!/bin/sh
	echo \$((\$(/bin/cat "$TMP/rtc/since_epoch") + \$1)) > "$TMP/rtc/since_epoch"
	[ ! -e "$TMP/away" ] || mv "$TMP/away" "$TMP/card"
END
run 'mv card away'
same 'card unchanged, checked in'

# A card this script cannot make sense of sleeps as before, unchecked.
setup "unknown filesystem" blank
run 'printf x | dd of=card bs=1 seek=8200 conv=notrunc 2>/dev/null'
same 'was not checked'

if [ "$FAILS" -gt 0 ]; then
	echo "$FAILS failed"
	exit 1
fi
echo "cardcheck ok"
