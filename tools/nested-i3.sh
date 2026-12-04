#!/usr/bin/env bash
# A headless two-monitor i3 session for testing glimmer without touching the
# desktop: one wide Xvfb screen that i3 splits into two outputs of different
# sizes (its `fake-outputs` option, as i3's own test suite does), picom for
# compositing (glimmer needs RGBA windows), and an i3 with its own socket.
#
# Limits: GTK sees one wide monitor, since Xvfb can't expose RandR monitors, so
# this checks glimmer against the window rects i3 reports per output, not GTK's
# own per-monitor handling.
#
# usage: tools/nested-i3.sh start DIR   start it; prints `export DISPLAY=... I3SOCK=...`
#        tools/nested-i3.sh stop DIR    stop everything started in DIR
#
# Workspace 1 is on the left output (fake-0, 1280x720 at 0,0) and workspace 2
# on the right one (fake-1, 1024x768 at 1280,0).
set -euo pipefail

usage() {
	printf 'usage: %s start|stop DIR\n' "${0##*/}" >&2
	exit 2
}

(($# == 2)) || usage
cmd=$1
dir=$2

wait_for() { # tries description command...
	local tries=$1 what=$2
	shift 2
	for ((i = 0; i < tries; i++)); do
		"$@" >/dev/null 2>&1 && return 0
		sleep 0.1
	done
	printf 'nested-i3: %s did not come up; logs are in %s\n' "$what" "$dir" >&2
	return 1
}

start() {
	mkdir -p "$dir"
	local n
	for ((n = 90; n < 200; n++)); do
		[[ -e /tmp/.X11-unix/X$n || -e /tmp/.X$n-lock ]] || break
	done
	local display=":$n"

	Xvfb "$display" -screen 0 2304x768x24 +extension Composite -nolisten tcp >"$dir/xvfb.log" 2>&1 &
	echo $! >"$dir/xvfb.pid"
	wait_for 100 Xvfb xdpyinfo -display "$display"

	DISPLAY=$display picom --backend xrender --config /dev/null >"$dir/picom.log" 2>&1 &
	echo $! >"$dir/picom.pid"

	cat >"$dir/i3.conf" <<-EOF
		ipc-socket $dir/i3.sock
		fake-outputs 1280x720+0+0,1024x768+1280+0
		font pango:monospace 8
		default_border pixel 2
		workspace 1 output fake-0
		workspace 2 output fake-1
	EOF
	DISPLAY=$display i3 -c "$dir/i3.conf" >"$dir/i3.log" 2>&1 &
	echo $! >"$dir/i3.pid"
	wait_for 100 i3 i3-msg -s "$dir/i3.sock" -t get_version

	printf 'export DISPLAY=%s I3SOCK=%s\n' "$display" "$dir/i3.sock" | tee "$dir/env"
}

stop() {
	local name pid
	for name in i3 picom xvfb; do
		[[ -f $dir/$name.pid ]] || continue
		pid=$(<"$dir/$name.pid")
		kill "$pid" 2>/dev/null || true
		rm -f "$dir/$name.pid"
	done
}

case $cmd in
start) start ;;
stop) stop ;;
*) usage ;;
esac
