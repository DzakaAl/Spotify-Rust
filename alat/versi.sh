#!/bin/sh
# Mencetak versi rilis berikutnya, atau tidak mencetak apa pun jika tidak perlu rilis.
# Pakai: alat/versi.sh [otomatis|major|minor|patch]
#
# Otomatis, menurut commit yang mengubah aplikasi sejak rilis terakhir:
#   feat(x)!: ...                     -> 1.0.0, 2.0.0, 3.0.0
#   feat(x): ...                      -> 0.1.0, 0.2.0, 0.3.0
#   fix, perf, refactor, style(x): ...-> 0.1.1, 0.1.2, 0.1.3
set -e
naik=${1:-otomatis}
terakhir=$(git tag --list 'v[0-9]*.[0-9]*.[0-9]*' --sort=-v:refname | head -n 1)
if [ -z "$terakhir" ]; then
    echo 0.1.0
    exit
fi
if [ "$naik" = otomatis ]; then
    commit=$(git log --format='%s%n%b' "$terakhir..HEAD" -- src ui build.rs Cargo.toml Cargo.lock)
    cocok() { printf '%s\n' "$commit" | grep -qE "$1"; }
    if cocok '^[a-z]+(\([^)]*\))?!: |^BREAKING CHANGE: '; then
        naik=major
    elif cocok '^feat(\([^)]*\))?: '; then
        naik=minor
    elif cocok '^(fix|perf|refactor|style)(\([^)]*\))?: '; then
        naik=patch
    else
        exit
    fi
fi
echo "${terakhir#v}" | awk -F. -v OFS=. -v naik="$naik" '
    naik == "major" { print $1 + 1, 0, 0 }
    naik == "minor" { print $1, $2 + 1, 0 }
    naik == "patch" { print $1, $2, $3 + 1 }'
