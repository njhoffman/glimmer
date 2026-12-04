#!/usr/bin/env bash
# A headless two-monitor i3 session for testing glimmer without touching the
# desktop: an unprivileged Xorg with the dummy video driver and two RandR
# outputs side by side, picom for compositing (glimmer needs RGBA windows),
# and an i3 with its own socket. GTK and i3 both see two real monitors.
#
# usage: tools/nested-i3.sh start DIR         start it; prints `export DISPLAY=... I3SOCK=... GLIMMER_HARNESS=DIR`
#        tools/nested-i3.sh stop DIR          stop everything started in DIR
#        tools/nested-i3.sh picom-stop DIR    stop only the compositor
#        tools/nested-i3.sh picom-start DIR   start the compositor again
#
# DUMMY0 (1280x720) holds workspace 1 and DUMMY1 (1024x768) workspace 2.
# LAYOUT places them: side (default; DUMMY1 right of DUMMY0), left (DUMMY1
# left of DUMMY0, so the primary monitor is not at 0,0), stacked (DUMMY1 below
# DUMMY0) or offset (side by side, DUMMY0 300 px lower).
#
# Needs Xorg (xserver-xorg-core), picom, i3, xrandr and xdpyinfo. The dummy
# driver comes from the system (xserver-xorg-video-dummy), from
# GLIMMER_XORG_DUMMY (a module directory holding drivers/dummy_drv.so), or, on
# apt systems without it, is downloaded and unpacked into
# ~/.cache/glimmer/xorg-dummy without sudo.
set -euo pipefail

usage() {
	printf 'usage: %s start|stop|picom-stop|picom-start DIR\n' "${0##*/}" >&2
	exit 2
}

(($# == 2)) || usage
cmd=$1
dir=$2

die() {
	printf 'nested-i3: %s\n' "$*" >&2
	exit 1
}

wait_for() { # tries description command...
	local tries=$1 what=$2
	shift 2
	for ((i = 0; i < tries; i++)); do
		"$@" >/dev/null 2>&1 && return 0
		sleep 0.1
	done
	die "$what did not come up; logs are in $dir"
}

# The real Xorg binary: the Xorg wrapper refuses to start off the console.
find_xorg() {
	local x
	for x in /usr/lib/xorg/Xorg /usr/libexec/Xorg /usr/lib/Xorg; do
		if [[ -x $x ]]; then
			echo "$x"
			return
		fi
	done
	die "no Xorg server found (install xserver-xorg-core)"
}

# The module directory holding the system's own drivers (fb, shadow, ...).
system_modules() {
	local m
	for m in /usr/lib/xorg/modules /usr/lib64/xorg/modules; do
		if [[ -d $m ]]; then
			echo "$m"
			return
		fi
	done
	die "no Xorg module directory found"
}

# A module directory that has drivers/dummy_drv.so.
dummy_modules() {
	local sys=$1 cache="${XDG_CACHE_HOME:-$HOME/.cache}/glimmer/xorg-dummy" found
	if [[ -n ${GLIMMER_XORG_DUMMY:-} ]]; then
		[[ -f $GLIMMER_XORG_DUMMY/drivers/dummy_drv.so ]] ||
			die "GLIMMER_XORG_DUMMY has no drivers/dummy_drv.so"
		echo "$GLIMMER_XORG_DUMMY"
		return
	fi
	if [[ -f $sys/drivers/dummy_drv.so ]]; then
		echo "$sys"
		return
	fi
	found=$(find "$cache" -name dummy_drv.so -print -quit 2>/dev/null || true)
	if [[ -z $found ]]; then
		command -v apt-get >/dev/null 2>&1 ||
			die "the Xorg dummy driver is missing; install it (xserver-xorg-video-dummy) or set GLIMMER_XORG_DUMMY"
		printf 'nested-i3: downloading the Xorg dummy driver into %s\n' "$cache" >&2
		mkdir -p "$cache/deb"
		(cd "$cache/deb" && apt-get download -q xserver-xorg-video-dummy >&2)
		dpkg -x "$cache"/deb/xserver-xorg-video-dummy_*.deb "$cache/root"
		found=$(find "$cache" -name dummy_drv.so -print -quit)
		[[ -n $found ]] || die "the downloaded package has no dummy_drv.so"
	fi
	echo "${found%/drivers/dummy_drv.so}"
}

picom_start() {
	DISPLAY=$(<"$dir/display") picom --backend xrender --config /dev/null >>"$dir/picom.log" 2>&1 &
	echo $! >"$dir/picom.pid"
}

# Stops the process recorded in DIR/NAME.pid and waits for it to exit.
stop_one() { # name
	local pid
	[[ -f $dir/$1.pid ]] || return 0
	pid=$(<"$dir/$1.pid")
	rm -f "$dir/$1.pid"
	kill "$pid" 2>/dev/null || return 0
	# Wait, so the display's lock file is gone before the next start.
	for _ in $(seq 50); do
		kill -0 "$pid" 2>/dev/null || return 0
		sleep 0.1
	done
}

start() {
	mkdir -p "$dir"
	local xorg sys dummy n display modulepath monitors
	xorg=$(find_xorg)
	sys=$(system_modules)
	dummy=$(dummy_modules "$sys")

	for ((n = 90; n < 200; n++)); do
		[[ -e /tmp/.X11-unix/X$n || -e /tmp/.X$n-lock ]] || break
	done
	display=":$n"

	cat >"$dir/xorg.conf" <<-EOF
		Section "ServerFlags"
		  Option "AutoAddDevices" "false"
		  Option "AutoEnableDevices" "false"
		  Option "DontVTSwitch" "true"
		  Option "AllowMouseOpenFail" "true"
		EndSection
		Section "Device"
		  Identifier "dummy"
		  Driver "dummy"
		  VideoRam 256000
		EndSection
		Section "Monitor"
		  Identifier "monitor"
		  HorizSync 5.0-1000.0
		  VertRefresh 5.0-200.0
		EndSection
		Section "Screen"
		  Identifier "screen"
		  Device "dummy"
		  Monitor "monitor"
		  DefaultDepth 24
		  SubSection "Display"
		    Depth 24
		    Virtual 4096 2160
		  EndSubSection
		EndSection
	EOF
	modulepath=$sys
	[[ $dummy == "$sys" ]] || modulepath="$dummy,$sys"
	"$xorg" "$display" -noreset -nolisten tcp -config "$dir/xorg.conf" -modulepath "$modulepath" \
		-logfile "$dir/xorg.log" >"$dir/xorg.out" 2>&1 &
	echo $! >"$dir/xorg.pid"
	wait_for 150 Xorg xdpyinfo -display "$display"

	# Two outputs of different sizes, so an offset bug shows.
	local pos0 pos1
	case ${LAYOUT:-side} in
	side) pos0=0x0 pos1=1280x0 ;;
	left) pos0=1024x0 pos1=0x0 ;;
	stacked) pos0=0x0 pos1=0x720 ;;
	offset) pos0=0x300 pos1=1280x0 ;;
	*) die "unknown LAYOUT ${LAYOUT}: use side, left, stacked or offset" ;;
	esac
	DISPLAY=$display xrandr --addmode DUMMY1 1024x768
	DISPLAY=$display xrandr --output DUMMY0 --mode 1280x720 --pos "$pos0" \
		--output DUMMY1 --mode 1024x768 --pos "$pos1"
	monitors=$(DISPLAY=$display xrandr --listmonitors | awk 'NR > 1 { print $NF }' | tr '\n' ' ')
	[[ $monitors == "DUMMY0 DUMMY1 " ]] || die "expected monitors DUMMY0 DUMMY1, got: $monitors"

	echo "$display" >"$dir/display"
	picom_start

	cat >"$dir/i3.conf" <<-EOF
		ipc-socket $dir/i3.sock
		font pango:monospace 8
		default_border pixel 2
		workspace 1 output DUMMY0
		workspace 2 output DUMMY1
	EOF
	DISPLAY=$display i3 -c "$dir/i3.conf" >"$dir/i3.log" 2>&1 &
	echo $! >"$dir/i3.pid"
	wait_for 100 i3 i3-msg -s "$dir/i3.sock" -t get_version

	printf 'export DISPLAY=%s I3SOCK=%s GLIMMER_HARNESS=%s\n' "$display" "$dir/i3.sock" "$dir" | tee "$dir/env"
}

stop() {
	local name
	for name in i3 picom xorg; do
		stop_one "$name"
	done
}

case $cmd in
start) start ;;
stop) stop ;;
picom-stop) stop_one picom ;;
picom-start) picom_start ;;
*) usage ;;
esac
