#!/bin/sh
# Tests for block-secrets.sh. Builds a throwaway git repo, stages good and bad
# changes, and checks the hook lets the good ones through and blocks the bad.
# Fake secrets are glued together at runtime so this file holds none itself.
set -eu

HOOK="$(cd "$(dirname "$0")" && pwd)/block-secrets.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT HUP INT TERM
cd "$TMP"
git init -q
git config user.email t@example.com
git config user.name t
git commit -q --allow-empty -m base

run() { # $1 = shell command Claude wants to run
	printf '{"tool_name":"Bash","tool_input":{"command":"%s"}}' "$1" |
		CLAUDE_PROJECT_DIR="$TMP" sh "$HOOK" 2>"$TMP/err"
}
expect() { # $1 = expected exit code, $2 = command, $3 = test name
	code=0
	run "$2" || code=$?
	if [ "$code" != "$1" ]; then
		echo "FAIL $3: expected exit $1, got $code" >&2
		cat "$TMP/err" >&2
		exit 1
	fi
	git reset -q --hard
	git clean -qfd
}
add() { # $1 = file, $2 = contents
	mkdir -p "$(dirname "$1")"
	printf '%s\n' "$2" >"$1"
	git add "$1"
}

add notes.md "hello"
expect 0 "ls -la" "non-git commands pass"
add notes.md "hello"
expect 0 "git commit -m ok" "clean commit passes"

add Config/retroachievements.toml "username = 'me'"
expect 2 "git commit -m x" "RA credentials file blocked"
add Config/retroachievements.toml.example "username = 'me'"
expect 0 "git commit -m x" "example file allowed"

add src/a.rs "password = \"hunter$((2 * 11))abc\""
expect 2 "git add -A && git commit -m x" "password literal blocked"
add README.md "password = \"your-ra-password\""
expect 0 "git commit -m x" "placeholder password allowed"
add src/b.rs "let t = \"gh""p_$(printf 'a%.0s' $(seq 36))\";"
expect 2 "git commit -m x" "GitHub token blocked"
add src/c.rs "-----BEGIN RSA PRIV""ATE KEY-----"
expect 2 "git commit -m x" "private key blocked"

add docs/setup.md "ssh root@192.$((84 + 84)).1.50"
expect 2 "git commit -m x" "home IP blocked"
add crates/x/tests/net.rs "const URL: &str = \"http://192.$((84 + 84)).1.42\";"
expect 0 "git commit -m x" "IP in tests allowed"
add docs/setup.md "ssh root@192.$((84 + 84)).1.50 # secret-scan: allow"
expect 0 "git commit -m x" "allow marker works"

mkdir -p Config
printf "password = 'hunter%s'\\n" "$((2 * 11))abc" >Config/retroachievements.toml
expect 2 "git add -A && git commit -m x" "new unstaged file scanned before add"

printf 'psk="hunter2hunter2"\n' >wifi.txt
git add wifi.txt
git commit -q -m local --no-verify
expect 2 "git push origin main" "unpushed commit scanned on push"

echo "block-secrets: all tests passed"
