#!/bin/sh
# Claude Code PreToolUse hook: stop Claude from committing or pushing secrets.
#
# Claude Code runs this before every Bash command Claude makes in this repo
# (wired up in .claude/settings.json) and sends the command as JSON on stdin.
# Commands other than `git commit` / `git push` pass straight through. For
# those two, the lines being added are scanned; on a hit the script prints
# what it found and exits 2, which tells Claude Code to block the command.
#
# False alarm? Use a placeholder (your-password, 192.0.2.1) or put
# `secret-scan: allow` on the line.
# Tested by .claude/hooks/test-block-secrets.sh (task test:hooks).

input=$(cat)
printf '%s' "$input" | grep -Eq 'git[^"]*[[:space:]](commit|push)([[:space:]]|\\|")' || exit 0

cd "${CLAUDE_PROJECT_DIR:-.}" || exit 0
tmp=$(mktemp -d) || exit 0
trap 'rm -rf "$tmp"' EXIT

# What would leave this machine: staged and unstaged edits (covers
# `commit -a`), new files git has not seen yet (covers `git add -A && git
# commit` in one command, since this runs before the add), plus commits not
# yet on any remote (covers `push`). This folder is skipped because the
# patterns below would match themselves. Note: `git -C <dir>` is not followed;
# the project folder is always the one checked.
{
	git diff --cached -- . ':!.claude/hooks'
	git diff -- . ':!.claude/hooks'
	git ls-files --others --exclude-standard -- . ':!.claude/hooks' |
		while IFS= read -r f; do git diff --no-index -- /dev/null "$f"; done
	git log -p --format= HEAD --not --remotes -- . ':!.claude/hooks' 2>/dev/null
} >"$tmp/diff"

# Added files whose name alone means "secret" (*.example files are fine).
grep -E '^\+\+\+ b/' "$tmp/diff" | sed 's|^+++ b/||' |
	grep -Ei '(^|/)(retroachievements\.toml|wpa_supplicant[^/]*\.conf|\.env(\.[^/]*)?|id_(rsa|ed25519|ecdsa)|[^/]*\.(pem|key|p12|pfx))$' |
	grep -v '\.example$' | sort -u | sed 's/^/  secret file: /' >"$tmp/hits"

# Added lines that look like a secret, as "file<TAB>line" (grep -E, not awk
# regexes, because some awks lack {n} counts).
awk '/^\+\+\+ b\// { f = substr($0, 7); next }
	/^\+/ && !/secret-scan: allow/ { print f "\t" substr($0, 2) }' "$tmp/diff" >"$tmp/added"

check() { # $1 = label, $2 = pattern, $3 = extra grep flag (optional)
	grep -E ${3:-} -- "$2" "$tmp/lines" | cut -c1-120 | sed "s/^/  $1: /" >>"$tmp/hits"
}
cp "$tmp/added" "$tmp/lines"
check "private key" '-----BEGIN [A-Z ]*PRIVATE KEY-----'
check "GitHub token" 'gh[pousr]_[A-Za-z0-9]{36}|github_pat_[A-Za-z0-9_]{20,}'
check "API key" 'sk-(ant-)?[A-Za-z0-9_-]{20,}|AKIA[0-9A-Z]{16}'
grep -Eiv 'your|example|placeholder|fixture|dummy|changeme|xxxx' "$tmp/added" >"$tmp/lines"
check "password or token" "(password|passwd|psk|api_?key|secret|token)[[:space:]]*[=:][[:space:]]*[\"'][^\"' ]{6,}[\"']" -i
grep -Ev '^([^	]*/)?(tests?/|test-)' "$tmp/added" >"$tmp/lines"
check "home network IP" '(^|[^0-9.])(192\.168|10\.[0-9]+|172\.(1[6-9]|2[0-9]|3[01]))\.[0-9]+\.[0-9]+'
sort -u "$tmp/hits" -o "$tmp/hits"

[ -s "$tmp/hits" ] || exit 0
{
	echo "Blocked by .claude/hooks/block-secrets.sh: this would commit or push what looks like a secret."
	cat "$tmp/hits"
	echo "Remove it (unstage it, or rewrite the unpushed commit). If it is a false alarm, use a placeholder or add 'secret-scan: allow' on that line."
} >&2
exit 2
