#!/bin/sh
set -eu

HERE="$(cd "$(dirname "$0")" && pwd)"
SCRIPT="$HERE/check-tree.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT HUP INT TERM

setup() {
	rm -rf "$TMP/spam build"
	mkdir -p "$TMP/spam build/System/web"
	touch "$TMP/spam build/System/slot" "$TMP/spam build/README.txt"
}

refuses() {
	! sh "$SCRIPT" "$TMP/spam build" 2>/dev/null || { echo "accepted a build with $1" >&2; exit 1; }
}

setup
sh "$SCRIPT" "$TMP/spam build" || { echo "refused a good build" >&2; exit 1; }

for d in Games Saves States Config Labels .hidden; do
	setup
	mkdir "$TMP/spam build/$d"
	refuses "an empty $d folder"
done

setup
touch "$TMP/spam build/spam.conf"
refuses "a stray file"

setup
rm "$TMP/spam build/System/slot"
refuses "no program"

setup
rm "$TMP/spam build/README.txt"
refuses "no guide"

echo "check-tree tests passed"
