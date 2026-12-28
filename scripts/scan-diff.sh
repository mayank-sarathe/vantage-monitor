#!/bin/sh
# Scans the lines a change ADDS for things that must never be committed:
# private keys, access tokens, passwords written into code, and email addresses.
#   scripts/scan-diff.sh <base-ref> [head-ref]      (default head: HEAD)
# Exits 1 and prints file:line for each hit (the secret itself is not printed).
# Allowed on purpose: noreply addresses and example.com / example.org.
set -eu
BASE=${1:?usage: scan-diff.sh <base-ref> [head-ref]}
HEAD_REF=${2:-HEAD}
TMP=$(mktemp)
trap 'rm -f "$TMP"' EXIT

# Added lines only, as "file:line:text". Binary files and lock files are skipped.
git diff --no-color --unified=0 "$BASE...$HEAD_REF" -- . ':(exclude)Cargo.lock' ':(exclude)*.png' ':(exclude)*.svg' |
    awk '
        /^\+\+\+ / { file = substr($0, 7); next }
        /^@@ /     { split($3, a, ","); line = substr(a[1], 2) + 0; next }
        /^\+/      { print file ":" line ":" substr($0, 2); line++ }
    ' > "$TMP"

fail=0
report() { # $1 = label, $2 = extended regular expression, $3 = optional allow-list expression
    hits=$(grep -E -i -e "$2" "$TMP" || true)
    if [ -n "${3:-}" ] && [ -n "$hits" ]; then
        hits=$(printf '%s\n' "$hits" | grep -E -i -v -e "$3" || true)
    fi
    if [ -n "$hits" ]; then
        fail=1
        printf '%s\n' "$hits" | cut -d: -f1,2 | sort -u | sed "s/^/$1: /"
    fi
}

report "private key"      '-----BEGIN [A-Z ]*PRIVATE KEY'
report "GitHub token"     '(ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,}'
report "AWS access key"   '(AKIA|ASIA)[0-9A-Z]{16}'
report "API key"          '(sk|pk|rk)[-_](live|test|proj)?[-_]?[A-Za-z0-9]{24,}|AIza[0-9A-Za-z_-]{35}|xox[abprs]-[A-Za-z0-9-]{10,}'
report "password in code" '(password|passwd|secret|api[_-]?key|token)["'"'"' ]*[:=] *["'"'"'][^"'"'"' ]{8,}["'"'"']'
report "email address"    '[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}' \
                          'noreply@|@users\.noreply\.github\.com|@example\.(com|org)|@v[0-9]|@[0-9a-f]{40}|git@github\.com|@[0-9]+\.service'
report "home folder path" '/home/[a-z][a-z0-9_-]+/' '/home/(u|user[0-9]?|you|me)/'

if [ "$fail" = 1 ]; then
    echo "scan-diff: the lines listed above need a look before this is committed." >&2
    exit 1
fi
echo "scan-diff: nothing found in $(wc -l < "$TMP") added lines."
