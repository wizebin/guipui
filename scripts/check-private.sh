#!/bin/sh
# Fails if anything private is in the repo, or in the built files it's given.
# scripts/check-private.sh [file ...]
# Words of your own to look for go in .private-words, one to a line, which git ignores.
set -eu

here=$(cd "$(dirname "$0")/.." && pwd)
words=$(mktemp)
names=$(mktemp)
trap 'rm -f "$words" "$names"' EXIT
user=$(id -un)
printf '%s\n' "$HOME" > "$words"
case $user in root | runner | user | ubuntu) ;; *) printf '%s\n' "$user" > "$names" ;; esac
[ ! -f "$here/.private-words" ] || grep -v '^$' "$here/.private-words" >> "$words"

failed=0
if [ $# -gt 0 ]; then
    for built in "$@"; do
        count=$({ LC_ALL=C grep -aoiF -f "$words" "$built" || true; LC_ALL=C grep -aoiwF -f "$names" "$built" || true; } | wc -l | tr -d ' ')
        [ "$count" = 0 ] || { echo "$built has something private in it $count times" >&2; failed=1; }
    done
    exit $failed
fi

cd "$here"
complain() { echo "$1" >&2; failed=1; }
git grep --cached -nIiF -f "$words" -- . && complain "Those lines have something private in them."
if [ -s "$names" ] && git grep --cached -nIiwF -f "$names" -- .; then complain "Those lines have your user name in them."; fi
git grep --cached -nIE '/(Users|home)/[A-Za-z]' -- . ':!scripts' | grep -vE '/home/(me|someone)\b' &&
    complain "Those lines have someone's folder in them."
git grep --cached -nIE 'BEGIN [A-Z ]*PRIVATE KEY|AKIA[0-9A-Z]{16}|gh[pousr]_[A-Za-z0-9]{30}' -- . ':!scripts' &&
    complain "Those lines look like secrets."
git grep --cached -nI "$(printf '\342\200\224')" -- . && complain "Those lines have em dashes in them."
# What others have pushed carries the address they chose.
if [ -z "${CI:-}" ] && git log --branches --not --remotes --format='%ae%n%ce' | sort -u | grep -v '@users.noreply.github.com$' | grep -v '^noreply@github.com$'; then
    complain "Those addresses are on commits."
fi
address=$(git config user.email || true)
case $address in '' | *@users.noreply.github.com) ;; *) complain "Commits would be made with a private address." ;; esac
exit $failed
