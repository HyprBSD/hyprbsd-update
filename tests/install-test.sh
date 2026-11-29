#!/bin/sh
#
# Checks make install and make dist: install copies a stand-in binary from
# CARGO_TARGET_DIR under DESTDIR and PREFIX, cargo never run; dist makes
# hyprbsd-update-<version>.tar.gz from the version's tag, in a scratch
# repository of this checkout's files (its .git and target/ left out). Runs
# as anyone.
#
#   tests/install-test.sh
#
# SPDX-License-Identifier: BSD-2-Clause

set -eu
top=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d -t update-install) && [ -d "$tmp" ] || exit 1
trap 'rm -rf "$tmp"' EXIT

failures=0
check() {
	if eval "$2"; then
		echo "ok    $1"
	else
		echo "FAIL  $1"
		failures=$((failures + 1))
	fi
}

mkdir -p "$tmp/target/release"
printf '#!/bin/sh\n' >"$tmp/target/release/hyprbsd-update"

# submake [variable=value...] make [arguments]: make without the calling
# make's variables or PREFIX, LOCALBASE, DESTDIR and CARGO_TARGET_DIR from
# the environment.
submake() {
	env -u MAKEFLAGS -u MFLAGS -u PREFIX -u LOCALBASE -u DESTDIR -u CARGO_TARGET_DIR "$@"
}
# install_to dir [make arguments]: make install into $tmp/dir, with cargo
# replaced by false.
install_to() {
	dir=$1
	shift
	submake make -C "$top" CARGO=false CARGO_TARGET_DIR="$tmp/target" DESTDIR="$tmp/$dir" "$@" install \
		>"$tmp/$dir.log" 2>&1
}
# files dir: the files installed under $tmp/dir, relative to it.
files() {
	(cd "$tmp/$1" && find . -type f | sort)
}

check "install: copies what make built, without cargo" "install_to default"
check "install: only the program, under /usr/local" '[ "$(files default)" = ./usr/local/bin/hyprbsd-update ]'
check "install: the program's mode is 555" \
	'[ "$(stat -f %Lp "$tmp/default/usr/local/bin/hyprbsd-update")" = 555 ]'
check "install: under another PREFIX" \
	'install_to opt PREFIX=/opt/update && [ "$(files opt)" = ./opt/update/bin/hyprbsd-update ]'

version=$(sed -n '/^\[package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$top/Cargo.toml")
mkdir "$tmp/repo"
(cd "$top" && tar -cf - --exclude ./.git --exclude ./target .) | tar -xf - --no-same-owner -C "$tmp/repo"
git -C "$tmp/repo" init -q
git -C "$tmp/repo" add -A
git -C "$tmp/repo" -c user.name=test -c user.email=test@example.invalid -c commit.gpgsign=false commit -qm test
git -C "$tmp/repo" tag "v$version"
check "dist: makes the tarball from the tag" \
	'submake make -C "$tmp/repo" CARGO_TARGET_DIR="$tmp/dist" dist >"$tmp/dist.log" 2>&1'
check "dist: its files are under hyprbsd-update-$version/" \
	'tar -tzf "$tmp/dist/hyprbsd-update-$version.tar.gz" | grep -qx "hyprbsd-update-$version/Cargo.lock" &&
		! tar -tzf "$tmp/dist/hyprbsd-update-$version.tar.gz" | grep -qv "^hyprbsd-update-$version/"'

[ "$failures" -eq 0 ] || {
	echo "install-test: $failures failed" >&2
	exit 1
}
echo "install-test: all passed"
