# Notices a card that was swapped or edited while the device slept. Sourced by sleep.sh.
#
# The kernel treats the card slot as "always in", so after a swap it goes on writing its old
# copy of the file index over the card's new one, and that damages the card. So before
# each sleep slot is paused, everything is written out, and the parts of the card a computer
# cannot add or remove files without changing are summed up: the first sectors, the FAT, the
# top folder and, on exFAT, the map of used clusters. The sum is made again after the wake,
# before anything may write. If it differs, the device restarts without writing.
#
# Everything needed after a wake is in memory by then: the card may be another one.
# A change that leaves all of those alone, such as a rename in a subfolder, is not seen.

MOUNTS="${AGS_MOUNTS:-/proc/mounts}"
BLOCK="${AGS_BLOCK:-/sys/block}"
PROC="${AGS_PROC:-/proc}"
SYSRQ="${AGS_SYSRQ:-/proc/sysrq-trigger}"
UPTIME="${AGS_UPTIME:-/proc/uptime}"
RMMOD="${AGS_RMMOD:-rmmod}"
# BaseOS's own `reboot` writes to the card first, even when forced. This one does not.
RESTART="${AGS_RESTART:-/usr/bin/busybox reboot -f -n}"
DIRECT="${AGS_DIRECT-iflag=direct,skip_bytes,count_bytes}"
CARD_HEAD="$RUN/slot-card.head"
CARD_BAD="$RUN/slot-card.bad"

card_dev=
card_ranges=
card_sum=
slot_pid=

# The card's own bytes, not the kernel's copy of them. BusyBox dd quietly falls back to that
# copy unless the block is a page or more and the length is whole sectors.
card_read() {
	dd if="$card_dev" bs=1M skip="$1" count="$2" "$DIRECT" 2>/dev/null || : > "$CARD_BAD"
}

# le OFFSET BYTES: a number in the card's first sectors.
le() {
	od -An -tu"$2" -j"$1" -N"$2" "$CARD_HEAD" | tr -d ' \n'
}

# Prints "offset length" in bytes for each part to sum up.
card_layout() {
	echo "0 4096"
	if [ "$(dd if="$CARD_HEAD" bs=1 skip=3 count=5 2>/dev/null)" = EXFAT ]; then
		sector=$((1 << $(le 108 1)))
		cluster=$((sector << $(le 109 1)))
		heap=$(($(le 88 4) * sector))
		echo "$(($(le 80 4) * sector)) $(($(le 84 4) * sector))"
		# Formatters put the map of used clusters first in the heap.
		echo "$heap $((($(le 92 4) / 8 + 512) / 512 * 512))"
		echo "$((heap + ($(le 96 4) - 2) * cluster)) $cluster"
		return 0
	fi
	[ "$(le 510 2)" = 43605 ] || return 1
	sector="$(le 11 2)"
	case "$sector" in
	512 | 1024 | 2048 | 4096) ;;
	*) return 1 ;;
	esac
	fat=$(($(le 14 2) * sector))
	size=$(($(le 22 2) * sector))
	if [ "$size" -ne 0 ]; then
		echo "$fat $size"
		echo "$((fat + $(le 16 1) * size)) $(($(le 17 2) * 32))"
		return 0
	fi
	size=$(($(le 36 4) * sector))
	cluster=$(($(le 13 1) * sector))
	echo "$fat $size"
	echo "$((fat + $(le 16 1) * size + ($(le 44 4) - 2) * cluster)) $cluster"
}

# Fails if any part could not be read.
card_total() {
	rm -f "$CARD_BAD"
	total="$(
		{
			cat "$BLOCK/$card_disk/device/cid" 2>/dev/null
			echo "$card_ranges" | while read -r off len; do
				card_read "$off" "$len"
			done
		} | md5sum
	)"
	[ ! -e "$CARD_BAD" ] && echo "$total"
}

slot_paused() {
	for t in "$PROC/$slot_pid"/task/*/stat; do
		case "$(sed 's/.*) //' "$t" 2>/dev/null)" in
		T* | '') ;;
		*) return 1 ;;
		esac
	done
	return 0
}

slot_pause() {
	slot_pid="${AGS_SLOT_PID:-$PPID}"
	# Run by hand, the parent is a shell and must be left alone.
	if ! cat "$PROC/$slot_pid/cmdline" 2>/dev/null | tr '\0' '\n' | grep -q '/slot$'; then
		slot_pid=
		return
	fi
	kill -STOP "$slot_pid" 2>/dev/null
	looks=0
	while ! slot_paused && [ "$looks" -lt 3 ]; do
		$SLEEP 1
		looks=$((looks + 1))
	done
}

slot_go() {
	[ -n "$slot_pid" ] && kill -CONT "$slot_pid" 2>/dev/null
	slot_pid=
}

# Call just before the suspend. Nothing may write to the card after this.
card_hold() {
	card_sum=
	slot_pause
	$SYNC
	card_dev="$(awk -v m="$SD" '$2 == m { d = $1 } END { print d }' "$MOUNTS" 2>/dev/null)"
	[ -n "$card_dev" ] || return 0
	card_disk="${card_dev##*/}"
	card_disk="${card_disk%p[0-9]*}"
	rm -f "$CARD_BAD"
	card_read 0 4096 > "$CARD_HEAD"
	[ ! -e "$CARD_BAD" ] && card_ranges="$(card_layout)" && card_sum="$(card_total)" || card_sum=
}

# Call first thing after the suspend. Does not return if the card changed.
card_release() {
	if [ -z "$card_sum" ]; then
		slot_go
		log "the card could not be read before sleep, so it was not checked"
		return 0
	fi
	read -r began _ < "$UPTIME"
	# The card can need a moment after a wake.
	tries_left=3
	while ! now_sum="$(card_total)" && [ "$tries_left" -gt 1 ]; do
		tries_left=$((tries_left - 1))
		$SLEEP 1
	done
	if [ "$now_sum" != "$card_sum" ]; then
		# slot stays paused: whatever it wrote now would damage the card.
		slot_pid=
		# This restarts at once, without the step where a loaded WiFi driver can hang.
		echo b > "$SYSRQ"
		$SLEEP 2
		$RMMOD 8821cs 2>/dev/null &
		$SLEEP 5
		$RESTART
		exit 1
	fi
	read -r ended _ < "$UPTIME"
	slot_go
	log "card unchanged, checked in $(awk -v a="$began" -v b="$ended" 'BEGIN { printf "%.2f", b - a }')s"
}
