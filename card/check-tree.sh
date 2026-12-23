#!/bin/sh
# Refuses a build that holds anything but System and README.txt at its top level.
#
# macOS Finder's "Replace" swaps a whole folder for the one being copied. A build that
# carries Games, Saves or Config, even empty, can therefore wipe the player's own.
# slot creates every folder it needs on the card when it starts.
set -eu

TREE="${1:?usage: check-tree.sh <build folder>}"

[ -f "$TREE/System/slot" ] || { echo "$TREE has no System/slot" >&2; exit 1; }
[ -f "$TREE/README.txt" ] || { echo "$TREE has no README.txt" >&2; exit 1; }

extra="$(find "$TREE" -mindepth 1 -maxdepth 1 ! -name System ! -name README.txt)"
[ -z "$extra" ] || {
	echo "a build may only hold System and README.txt, found:" >&2
	echo "$extra" >&2
	exit 1
}
