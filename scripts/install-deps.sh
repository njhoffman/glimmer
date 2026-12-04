#!/usr/bin/env bash
# Install the system packages glimmer needs to build: the GTK 3 development
# files (which bring glib, cairo, pango, atk and gdk-pixbuf), pkg-config and a
# C compiler. Does nothing when they are already present.
#
# Usage: scripts/install-deps.sh [--check]
#   --check  only report what is missing; exit 1 if anything is
#
# Supports apt (Debian, Ubuntu), dnf (Fedora), pacman (Arch) and zypper
# (openSUSE). Runs the package manager through sudo unless already root.
set -euo pipefail

check_only=0
case "${1:-}" in
"") ;;
--check) check_only=1 ;;
-h | --help)
	printf 'usage: %s [--check]\n' "${0##*/}"
	exit 0
	;;
*)
	printf 'install-deps: unknown argument: %s\n' "$1" >&2
	exit 2
	;;
esac

missing=()
command -v pkg-config >/dev/null 2>&1 || missing+=("pkg-config")
if command -v pkg-config >/dev/null 2>&1 && ! pkg-config --exists gtk+-3.0; then
	missing+=("GTK 3 development files (gtk+-3.0)")
fi
command -v cc >/dev/null 2>&1 || missing+=("a C compiler (cc)")

if ! command -v cargo >/dev/null 2>&1; then
	printf 'install-deps: cargo not found; install a Rust toolchain from https://rustup.rs\n' >&2
	exit 1
fi

if ((${#missing[@]} == 0)); then
	printf 'install-deps: all build dependencies are present\n'
	exit 0
fi

printf 'install-deps: missing: %s\n' "${missing[0]}"
for item in "${missing[@]:1}"; do
	printf '              %s\n' "$item"
done

if ((check_only)); then
	exit 1
fi

if command -v apt-get >/dev/null 2>&1; then
	update=(apt-get update)
	install=(apt-get install -y libgtk-3-dev pkg-config build-essential)
elif command -v dnf >/dev/null 2>&1; then
	update=()
	install=(dnf install -y gtk3-devel pkgconf-pkg-config gcc)
elif command -v pacman >/dev/null 2>&1; then
	update=()
	install=(pacman -S --needed --noconfirm gtk3 pkgconf gcc)
elif command -v zypper >/dev/null 2>&1; then
	update=()
	install=(zypper --non-interactive install gtk3-devel pkg-config gcc)
else
	printf 'install-deps: no supported package manager (apt-get, dnf, pacman, zypper) found.\n' >&2
	printf 'install-deps: install the GTK 3 development package, pkg-config and a C compiler by hand.\n' >&2
	exit 1
fi

as_root=()
if ((EUID != 0)); then
	if ! command -v sudo >/dev/null 2>&1; then
		printf 'install-deps: not root and sudo is not available; run as root:\n  %s\n' "${install[*]}" >&2
		exit 1
	fi
	as_root=(sudo)
fi

if ((${#update[@]})); then
	printf 'install-deps: running: %s\n' "${as_root[*]:+${as_root[*]} }${update[*]}"
	"${as_root[@]}" "${update[@]}"
fi
printf 'install-deps: running: %s\n' "${as_root[*]:+${as_root[*]} }${install[*]}"
"${as_root[@]}" "${install[@]}"

if ! pkg-config --exists gtk+-3.0; then
	printf 'install-deps: packages installed, but pkg-config still cannot find gtk+-3.0\n' >&2
	exit 1
fi
printf 'install-deps: build dependencies installed\n'
