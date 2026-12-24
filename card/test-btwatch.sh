#!/bin/sh
# Runs btwatch.sh's loop against fakes. The fake sleep is the clock: each call moves time on
# five seconds, runs one line of the scenario, and stops the loop after the last.
set -eu

HERE="$(cd "$(dirname "$0")" && pwd)"
SCRIPT="$HERE/System/btwatch.sh"
SHELL_CMD="${TEST_SH:-sh}"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT HUP INT TERM
FAILS=0
MAC="AA:BB:CC:DD:EE:FF"
OTHER="11:22:33:44:55:66"
LOG="$TMP/card/Logs/btwatch.log"

fail() {
	echo "FAIL: $*"
	[ -f "$LOG" ] && sed 's/^/    /' "$LOG"
	FAILS=$((FAILS + 1))
}

mkdir -p "$TMP/bin"

# The shape dbus-send prints: the headset, its audio stream, and a second headset.
cat > "$TMP/bin/dbus-send" <<'FAKE'
#!/bin/sh
echo asked >> "$T/dbus.log"
[ -e "$T/nobluez" ] && exit 1
dev=/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF
cat <<OUT
method return time=1.2 sender=:1.3 -> destination=:1.9 serial=70 reply_serial=2
   array [
      dict entry(
         object path "$dev"
         array [
            dict entry(
               string "org.bluez.Device1"
               array [
                  dict entry(
                     string "Connected"
                     variant                         boolean true
                  )
                  dict entry(
                     string "UUIDs"
                     variant                         array [
                           string "0000110b-0000-1000-8000-00805f9b34fb"
                        ]
                  )
               ]
            )
            dict entry(
               string "org.bluez.MediaControl1"
               array [
                  dict entry(
                     string "Connected"
                     variant                         boolean true
                  )
               ]
            )
         ]
      )
      dict entry(
         object path "$dev/sep1/fd0"
         array [
            dict entry(
               string "org.bluez.MediaTransport1"
               array [
                  dict entry(
                     string "State"
                     variant                         string "$(cat "$T/state")"
                  )
                  dict entry(
                     string "Volume"
                     variant                         uint16 80
                  )
               ]
            )
         ]
      )
      dict entry(
         object path "/org/bluez/hci0/dev_11_22_33_44_55_66"
         array [
            dict entry(
               string "org.bluez.Device1"
               array [
                  dict entry(
                     string "Connected"
                     variant                         boolean $(cat "$T/other")
                  )
               ]
            )
         ]
      )
   ]
OUT
FAKE
cat > "$TMP/bin/hciconfig" <<'FAKE'
#!/bin/sh
[ -e "$T/noradio" ] && exit 1
acl=$(($(cat "$T/acl") + $(cat "$T/rate")))
echo "$acl" > "$T/acl"
printf 'hci0:\tType: Primary  Bus: UART\n\tBD Address: 68:8F:C9:00:00:01  ACL MTU: 1021:8  SCO MTU: 255:12\n\tUP RUNNING PSCAN \n'
printf '\tRX bytes:%s acl:9 sco:0 events:7 errors:0\n\tTX bytes:900 acl:%s sco:0 commands:3 errors:2\n\n' "$((acl * 30))" "$acl"
FAKE
cat > "$TMP/bin/sleep" <<'FAKE'
#!/bin/sh
read -r t _ < "$T/uptime"
echo "$((${t%%.*} + 5)).25 0" > "$T/uptime.new" && mv "$T/uptime.new" "$T/uptime"
n=$(($(cat "$T/step") + 1))
echo "$n" > "$T/step"
[ "$n" -le "$(wc -l < "$T/scenario")" ] || { kill "$PPID"; exit 0; }
eval "$(sed -n "${n}p" "$T/scenario")"
FAKE
chmod 755 "$TMP/bin/"*
export T="$TMP"
export ROUTE="$TMP/run/slotbt.audio" RUN="$TMP/run" CONF="$TMP/card/Config/spam.conf"

reset() {
	rm -rf "$TMP/run" "$TMP/card" "$TMP/dbus.log" "$TMP/noradio" "$TMP/nobluez"
	mkdir -p "$TMP/run" "$TMP/card/Logs" "$TMP/card/Config" "$TMP/net/wlan0"
	echo down > "$TMP/net/wlan0/operstate"
	echo "100.25 0" > "$TMP/uptime"
	echo "0.52 0.4 0.3 1/90 400" > "$TMP/load"
	echo active > "$TMP/state"
	echo false > "$TMP/other"
	echo 1000 > "$TMP/acl"
	echo 300 > "$TMP/rate"
	echo 0 > "$TMP/step"
	for m in "$MAC" "$OTHER"; do
		mkdir -p "$TMP/store/00:00:00:00:00:01/$m"
		echo 'Trusted=true' > "$TMP/store/00:00:00:00:00:01/$m/info"
	done
	echo "$MAC" > "$ROUTE"
}

# Runs the scenario on stdin, one line for each look after the first.
run() {
	cat > "$TMP/scenario"
	AGS_RUN="$RUN" SLOT_ROOT="$TMP/card" AGS_DBUS_SEND="$TMP/bin/dbus-send" \
		AGS_HCICONFIG="$TMP/bin/hciconfig" AGS_NET_SYS="$TMP/net" AGS_BT_STORE="$TMP/store" AGS_UPTIME="$TMP/uptime" \
		AGS_LOADAVG="$TMP/load" AGS_SLEEP="$TMP/bin/sleep" \
		$SHELL_CMD "$SCRIPT" loop > "$TMP/out" 2>&1 || true
	# Anything the script complains about would be lost on the device.
	grep -v -i terminated "$TMP/out" | grep . && fail "the script printed something" || true
}

has() {
	grep -q -e "$1" "$LOG" 2>/dev/null
}

count_of() {
	grep -c -e "$1" "$LOG" 2>/dev/null || true
}

# Nothing playing: no questions asked, nothing written.
reset
rm "$ROUTE"
run <<'S'
:
:
S
[ ! -e "$TMP/dbus.log" ] || fail "asked BlueZ with no headset playing"
[ ! -e "$LOG" ] || fail "wrote to the card with no headset playing"

# Good sound for two minutes, then a disconnect by hand.
reset
{
	for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 \
		31 32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55; do echo :; done
	echo "echo $MAC > \$RUN/slotbt.parked; rm \$ROUTE"
	echo :
} > "$TMP/s"
run < "$TMP/s"
has 'DD:EE:FF' && fail "wrote more of the address than its end"
has '\.\.EE:FF disconnected by hand' || fail "a disconnect by hand was not recorded"
[ "$(count_of 'state=active')" = 12 ] || fail "$(count_of 'state=active') lines kept, not the last minute"
has 'state=active connected=1 volume=80 sent=300 got=9000 errors=2 wifi=down load=0.52' || fail "a line is wrong"
has 'processor time' || fail "no processor time"
[ "$(count_of 'disconnected by hand')" = 1 ] || fail "one disconnect was recorded twice"
has 'no sound leaving' && fail "good sound was called silence"
[ "$(wc -l < "$LOG")" -eq 15 ] || fail "$(wc -l < "$LOG") lines written, 15 expected"

# The other ways a headset stops.
reset
run <<'S'
:
echo bluetooth=off > $CONF; rm $ROUTE
S
has 'Bluetooth Audio turned off' || fail "the setting was not named"
reset
run <<'S'
:
rm $ROUTE
S
has 'lost, nobody asked for it' || fail "a lost link was not named"
reset
run <<S
:
rm -r \$T/store/00:00:00:00:00:01/$MAC \$ROUTE
S
has 'forgotten in the Headsets list' || fail "a forgotten headset was not named"

# Off and on again between two looks. BusyBox compares file times in whole seconds.
reset
run <<'S'
:
/bin/sleep 1.1; echo AA:BB:CC:DD:EE:FF > $ROUTE.tmp; mv $ROUTE.tmp $ROUTE
:
S
has 'stopped and started again' || fail "a quick off and on was missed"
[ "$(count_of 'watching')" = 2 ] || fail "did not start again after a quick off and on"

# The sound moves to another headset.
reset
run <<S
echo true > \$T/other
:
echo $OTHER > \$ROUTE
:
S
has 'connected=2' || fail "a second connected headset was not counted"
has 'left, the sound moved to \.\.55:66' || fail "the move was not named"
has 'watching \.\.55:66' || fail "the second headset is not watched"

# Silence while everything says playing: recorded once, and again when it ends.
reset
run <<'S'
:
echo 0 > $T/rate
:
:
:
:
echo 300 > $T/rate
:
S
[ "$(count_of 'no sound leaving the radio')" = 1 ] || fail "silence was not recorded once"
has 'leaving the radio again after 20s' || fail "the end of the silence is missing or its length wrong"

# One quiet look is not silence, and a flapping link does not fill the card.
reset
run <<'S'
:
echo 0 > $T/rate
echo 300 > $T/rate
:
S
has 'no sound leaving' && fail "one quiet look was called silence"
reset
run <<'S'
:
echo 0 > $T/rate
:
echo 300 > $T/rate
echo 0 > $T/rate
:
:
S
[ "$(count_of 'processor time')" = 1 ] || fail "two silences within a minute saved two minutes of lines"

# The radio restarts or does not answer: no made-up numbers.
reset
run <<'S'
:
echo 5 > $T/acl
: > $T/noradio
: > $T/nobluez
rm $ROUTE
S
has 'sent=?' || fail "a counter that went back gave a number"
has 'state=? connected=? volume=?' || fail "no answer from BlueZ was not shown as one"
has 'no sound leaving' && fail "a missing answer was called silence"

# Going to sleep: nothing is written until after the wake.
reset
run <<'S'
:
: > $RUN/slotbt.asleep; rm $ROUTE; cp $T/card/Logs/btwatch.log $T/before
:
cmp $T/before $T/card/Logs/btwatch.log || : > $T/wrote; rm $RUN/slotbt.asleep
echo AA:BB:CC:DD:EE:FF > $ROUTE
:
S
[ ! -e "$TMP/wrote" ] || fail "wrote to the card while asleep"
has 'lost, nobody' && fail "sleep was called a lost link"
[ "$(count_of 'watching')" = 2 ] || fail "did not start again after a sleep"

# A sleep that begins and ends between two looks: the headset is gone or back in a new file.
reset
run <<'S'
:
rm $ROUTE; echo "400.25 0" > $T/uptime
:
echo AA:BB:CC:DD:EE:FF > $ROUTE
/bin/sleep 1.1; echo AA:BB:CC:DD:EE:FF > $ROUTE; echo "900.25 0" > $T/uptime
:
S
{ has 'lost, nobody' || has 'stopped and'; } && fail "a short sleep was called a loss"
[ "$(count_of 'watching')" = 3 ] || fail "did not start again after a short sleep"

# A driver that does not count packets: every line says 0, and that is not silence.
reset
echo 0 > "$TMP/rate"
run <<'S'
:
:
:
S
has 'no sound leaving' && fail "a radio that never counted was called silent"

# The time used is this script's own, not that of a fresh subshell.
reset
run <<'S'
awk 'BEGIN { for (i = 0; i < 6000000; i++) x += i }'
rm $ROUTE
S
grep 'processor time' "$LOG" | grep -q '[1-9]' || fail "the processor time is always zero"

# A full log is put aside.
reset
head -c 70000 /dev/zero | tr '\0' x > "$LOG"
run <<'S'
:
S
[ -f "$LOG.1" ] && [ "$(wc -c < "$LOG")" -lt 1000 ] || fail "a full log was not put aside"

[ "$FAILS" -eq 0 ] || { echo "btwatch: $FAILS failed"; exit 1; }
echo "btwatch: all passed"
