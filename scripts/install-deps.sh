#!/usr/bin/env bash
# Install the system packages glimmer needs to build: the GTK 3 development
# files (which bring glib, cairo, pango, atk and gdk-pixbuf), pkg-config and a
# C compiler. With --dev, also the tools its tests use: Xorg with the dummy
# video driver, picom, i3, xterm, the X utilities, bats, shellcheck and just.
# Installs only what is missing; does nothing when everything is present.
#
# Usage: scripts/install-deps.sh [--dev] [--check]
#   --dev    also the test tools (apt only)
#   --check  only report what is missing; exit 1 if anything is
#
# Supports apt (Debian, Ubuntu), dnf (Fedora), pacman (Arch) and zypper
# (openSUSE) for the build dependencies. Runs the package manager through sudo
# unless already root. GLIMMER_DEPS_ROOT prefixes the file checks (for tests).
set -euo pipefail

check_only=0
dev=0
for arg in "$@"; do
	case "$arg" in
	--check) check_only=1 ;;
	--dev) dev=1 ;;
	-h | --help)
		printf 'usage: %s [--dev] [--check]\n' "${0##*/}"
		exit 0
		;;
	*)
		printf 'install-deps: unknown argument: %s\n' "$arg" >&2
		exit 2
		;;
	esac
done

have() { command -v "$1" >/dev/null 2>&1; }
root=${GLIMMER_DEPS_ROOT:-}

missing=()
have pkg-config || missing+=("pkg-config")
if have pkg-config && ! pkg-config --exists gtk+-3.0; then
	missing+=("GTK 3 development files (gtk+-3.0)")
fi
have cc || missing+=("a C compiler (cc)")

# Test tools, as "what is missing<TAB>apt package".
dev_missing=()
if ((dev)); then
	[[ -x $root/usr/lib/xorg/Xorg ]] || dev_missing+=($'Xorg server\txserver-xorg-core')
	[[ -e $root/usr/lib/xorg/modules/drivers/dummy_drv.so ]] ||
		dev_missing+=($'Xorg dummy video driver\txserver-xorg-video-dummy')
	have picom || dev_missing+=($'picom\tpicom')
	have i3 || dev_missing+=($'i3\ti3-wm')
	have xterm || dev_missing+=($'xterm\txterm')
	{ have xwininfo && have xdpyinfo; } || dev_missing+=($'xwininfo, xdpyinfo\tx11-utils')
	have xrandr || dev_missing+=($'xrandr\tx11-xserver-utils')
	have python3 || dev_missing+=($'python3\tpython3')
	have bats || dev_missing+=($'bats\tbats')
	have shellcheck || dev_missing+=($'shellcheck\tshellcheck')
	have just || dev_missing+=($'just\tjust')
fi

# cargo comes from rustup, not the package manager: listed with the rest,
# then reported again after any packages are installed.
cargo_hint='cargo (install a Rust toolchain from https://rustup.rs)'
no_cargo=0
have cargo || no_cargo=1

if ((${#missing[@]} + ${#dev_missing[@]} + no_cargo == 0)); then
	printf 'install-deps: all %s are present\n' "$( ((dev)) && echo 'build and test dependencies' || echo 'build dependencies')"
	exit 0
fi

label='missing:'
# ${a[@]+...}: an empty array is an unbound variable to bash before 4.4.
items=(${missing[@]+"${missing[@]}"} ${dev_missing[@]+"${dev_missing[@]%%$'\t'*}"})
((no_cargo)) && items+=("$cargo_hint")
for item in "${items[@]}"; do
	[[ -n $item ]] || continue
	printf 'install-deps: %-8s %s\n' "$label" "$item"
	label=''
done

if ((check_only)); then
	exit 1
fi

if ((${#missing[@]} + ${#dev_missing[@]} == 0)); then
	printf 'install-deps: %s\n' "$cargo_hint" >&2
	exit 1
fi

if have apt-get; then
	update=(apt-get update)
	build_pkgs=(libgtk-3-dev pkg-config build-essential)
	install=(apt-get install -y)
elif have dnf; then
	update=()
	build_pkgs=(gtk3-devel pkgconf-pkg-config gcc)
	install=(dnf install -y)
elif have pacman; then
	update=()
	build_pkgs=(gtk3 pkgconf gcc)
	install=(pacman -S --needed --noconfirm)
elif have zypper; then
	update=()
	build_pkgs=(gtk3-devel pkg-config gcc)
	install=(zypper --non-interactive install)
else
	printf 'install-deps: no supported package manager (apt-get, dnf, pacman, zypper) found.\n' >&2
	printf 'install-deps: install the GTK 3 development package, pkg-config and a C compiler by hand.\n' >&2
	exit 1
fi

if ((${#dev_missing[@]})) && ! have apt-get; then
	printf 'install-deps: --dev installs packages with apt only; install the tools listed above by hand.\n' >&2
	exit 1
fi

pkgs=()
((${#missing[@]})) && pkgs+=("${build_pkgs[@]}")
((${#dev_missing[@]})) && pkgs+=("${dev_missing[@]#*$'\t'}")
install+=("${pkgs[@]}")

as_root=()
if ((EUID != 0)); then
	if ! have sudo; then
		printf 'install-deps: not root and sudo is not available; run as root:\n  %s\n' "${install[*]}" >&2
		exit 1
	fi
	as_root=(sudo)
fi

if ((${#update[@]})); then
	printf 'install-deps: running: %s\n' "${as_root[*]:+${as_root[*]} }${update[*]}"
	${as_root[@]+"${as_root[@]}"} "${update[@]}"
fi
printf 'install-deps: running: %s\n' "${as_root[*]:+${as_root[*]} }${install[*]}"
${as_root[@]+"${as_root[@]}"} "${install[@]}"

if ((${#missing[@]})) && ! pkg-config --exists gtk+-3.0; then
	printf 'install-deps: packages installed, but pkg-config still cannot find gtk+-3.0\n' >&2
	exit 1
fi
printf 'install-deps: dependencies installed\n'
if ((no_cargo)); then
	printf 'install-deps: still missing: %s\n' "$cargo_hint" >&2
	exit 1
fi
