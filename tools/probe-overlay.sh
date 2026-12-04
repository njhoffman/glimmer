#!/usr/bin/env bash
# Check where glimmer draws its overlay, inside a session from nested-i3.sh.
# Opens one xterm per workspace (1 on the left output, 2 on the right), starts
# GLIMMER (a built binary), focuses each xterm in turn and compares the
# overlay's X geometry with the rect i3 reports for the focused window. First
# checks that glimmer's GTK sees two monitors (EXPECT_MONITORS), so placement is
# tested across real monitors. Then restarts i3 in place and checks again,
# since glimmer must reconnect. Then switches to an empty workspace (the
# overlay must go at once, not when its timer ends), and checks the CSS
# classes from a rules file, including after a title change, and runs
# `glimmer preview` beside it, and edits the theme and rules under it.
# Last, stops the compositor (no overlay may be
# drawn: it would be opaque) and starts it again (the focused window's overlay
# must appear without another focus change).
#
# usage: tools/probe-overlay.sh GLIMMER STYLES    (DISPLAY and I3SOCK from nested-i3.sh)
# Prints one line per check and exits 1 if any overlay is misplaced or missing.
set -euo pipefail

glimmer=$1
styles=$2
: "${DISPLAY:?run inside nested-i3.sh (source its env file)}"
: "${I3SOCK:?run inside nested-i3.sh (source its env file)}"

i3() { i3-msg -s "$I3SOCK" "$@" >/dev/null; }

# Rect of the focused window, as "x y width height", where an overlay can
# cover it: with GDK_SCALE N, overlays sit on an N-pixel grid, so the rect
# is rounded outward to it (as glimmer does).
focused_rect() {
	i3-msg -s "$I3SOCK" -t get_tree | python3 -c '
import json, os, sys
def walk(n):
    if n.get("focused"):
        return n
    for c in n.get("nodes", []) + n.get("floating_nodes", []):
        f = walk(c)
        if f:
            return f
r = walk(json.load(sys.stdin))["rect"]
s = int(os.environ.get("GDK_SCALE") or 1)
x0, y0 = r["x"] // s * s, r["y"] // s * s
x1, y1 = -(-(r["x"] + r["width"]) // s) * s, -(-(r["y"] + r["height"]) // s) * s
print(x0, y0, x1 - x0, y1 - y0)'
}

# Geometry of glimmer's overlay windows, as "x y width height" lines.
# xwininfo fails when a window vanishes mid-walk; that read counts as empty.
overlay_rects() {
	{ xwininfo -root -tree 2>/dev/null || true; } | awk '/"__GLIMMER_WINDOW__"/ {
		for (i = 1; i <= NF; i++) if ($i ~ /^[0-9]+x[0-9]+\+-?[0-9]+\+-?[0-9]+$/) g = $i
		split(g, a, /[x+]/); print a[3], a[4], a[1], a[2] }'
}

pids=()
# shellcheck disable=SC2329 # run by the EXIT trap
cleanup() { kill "${pids[@]}" 2>/dev/null || true; }
trap cleanup EXIT

for ws in 1 2; do
	i3 workspace "$ws"
	# No shell, so no prompt rewrites the title the rules round sets.
	xterm -name "probe-$ws" -e sleep infinity &
	pids+=($!)
	for _ in $(seq 50); do
		[[ $(i3-msg -s "$I3SOCK" -t get_tree) == *'"instance":"probe-'$ws'"'* ]] && break
		sleep 0.1
	done
done

log=$(mktemp)
# Overlays of windows that lost focus stay this long, with .leaving.
linger_ms=700
# The theme and rules live in a scratch config dir, so the reload round can
# edit them; theme.css is a link to styles/real.css, as a theme switcher
# would leave it.
conf_root=$(mktemp -d)
# glimmer's per-display lock goes here, not in the real runtime directory.
export XDG_RUNTIME_DIR=$conf_root/run
mkdir -m 700 "$XDG_RUNTIME_DIR"
conf=$conf_root/glimmer
mkdir "$conf"
mkdir "$conf/styles"
cp "$styles" "$conf/styles/real.css"
ln -s styles/real.css "$conf/theme.css"
rules=$conf/rules.toml
cat >"$rules" <<'EOF'
[[rule]]
title = "^probe video$"
add = "video"
EOF
NO_AT_BRIDGE=1 GLIMMER_DISMOUNT_MS=10000 RUST_LOG=${PROBE_LOG:-glimmer=debug} \
	"$glimmer" --styles "$conf/theme.css" --rules "$rules" --linger "$linger_ms" 2>"$log" &
glimmer_pid=$!
pids+=("$glimmer_pid")

# Waits until glimmer has logged its Nth connection to i3.
wait_connected() { # count
	for _ in $(seq 100); do
		(($(grep -c 'connected to i3' "$log") >= $1)) && return 0
		sleep 0.1
	done
	printf 'FAIL glimmer did not connect to i3 (connection %s); its log:\n' "$1"
	cat "$log"
	exit 1
}

failed=0
check_round() { # label
	for ws in 1 2 1 2; do
		i3 "[instance=\"^probe-$ws\$\"] focus"
		want=$(focused_rect)
		# Overlays live 2 s after the last event; poll well within that.
		for _ in $(seq 15); do
			sleep 0.1
			got=$(overlay_rects)
			[[ $got == "$want" ]] && break
		done
		if [[ $got == "$want" ]]; then
			printf 'ok   %s, workspace %s: overlay at %s\n' "$1" "$ws" "$got"
		else
			printf 'FAIL %s, workspace %s: window at %s, overlay at %s\n' "$1" "$ws" "$want" "${got:-<none>}"
			{ xwininfo -root -tree 2>&1 | grep -E 'GLIMMER|rror' || echo 'no glimmer window, no X error'; } |
				sed 's/^ */       xwininfo: /'
			failed=1
		fi
		sleep 0.3
	done
}

# Polls for the overlay to be at WANT (or absent, for WANT empty) for up to
# 1.5 s; prints what it last saw.
expect_overlay() { # want
	local got
	for _ in $(seq 15); do
		sleep 0.1
		got=$(overlay_rects)
		[[ $got == "$1" ]] && break
	done
	echo "$got"
}

check() { # label want got
	if [[ $3 == "$2" ]]; then
		printf 'ok   %s: %s\n' "$1" "${3:-no overlay}"
	else
		printf 'FAIL %s: expected %s, overlay at %s\n' "$1" "${2:-no overlay}" "${3:-<none>}"
		failed=1
	fi
}

wait_logged() { # pattern
	for _ in $(seq 50); do
		grep -q "$1" "$log" && return 0
		sleep 0.1
	done
	return 1
}

empty_workspace_round() {
	local want
	i3 '[instance="^probe-1$"] focus'
	want=$(focused_rect)
	check "before the switch, workspace 1" "$want" "$(expect_overlay "$want")"
	i3 workspace 3
	check "empty workspace 3: overlay cleared" "" "$(expect_overlay "")"
	i3 '[instance="^probe-1$"] focus'
	check "back on workspace 1" "$want" "$(expect_overlay "$want")"
}

# The X window id of the xterm for workspace WS.
xterm_window() { # ws
	i3-msg -s "$I3SOCK" -t get_tree | python3 -c '
import json, sys
want = "probe-" + sys.argv[1]
def walk(n):
    if (n.get("window_properties") or {}).get("instance") == want:
        return n["window"]
    for c in n.get("nodes", []) + n.get("floating_nodes", []):
        w = walk(c)
        if w:
            return w
print(walk(json.load(sys.stdin)))' "$1"
}

# Waits for glimmer to log a line matching PATTERN (an ERE) after line FROM.
logged_after() { # from pattern
	for _ in $(seq 30); do
		tail -n +"$(($1 + 1))" "$log" | grep -qE "$2" && return 0
		sleep 0.1
	done
	return 1
}

check_logged() { # label from pattern
	if logged_after "$2" "$3"; then
		printf 'ok   %s\n' "$1"
	else
		printf 'FAIL %s: glimmer logged no line matching: %s\n' "$1" "$3"
		failed=1
	fi
}

rules_round() {
	local win from
	win=$(xterm_window 1)
	# Focus moves away first: re-focusing a focused window sends no event.
	i3 '[instance="^probe-2$"] focus'
	from=$(wc -l <"$log")
	i3 '[instance="^probe-1$"] focus'
	check_logged "overlay gets class-XTerm and instance-probe-1" "$from" \
		'create overlay .* classes \["class-XTerm", "instance-probe-1"\]$'

	from=$(wc -l <"$log")
	xprop -id "$win" -f _NET_WM_NAME 8u -set _NET_WM_NAME "probe video"
	xprop -id "$win" -set WM_NAME "probe video"
	check_logged "title matches a rule: video added on the live overlay" "$from" \
		'retitle overlay .* classes \["class-XTerm", "instance-probe-1", "video"\]$'

	from=$(wc -l <"$log")
	xprop -id "$win" -f _NET_WM_NAME 8u -set _NET_WM_NAME "probe plain"
	xprop -id "$win" -set WM_NAME "probe plain"
	check_logged "title stops matching: video removed" "$from" \
		'retitle overlay .* classes \["class-XTerm", "instance-probe-1"\]$'
}

# `glimmer preview` beside the running glimmer: a second overlay over the
# focused window for its duration, gone when the command exits.
preview_round() {
	local want count
	i3 '[instance="^probe-2$"] focus'
	want=$(focused_rect)
	expect_overlay "$want" >/dev/null
	NO_AT_BRIDGE=1 "$glimmer" preview --duration 1500 themes/flash.css 2>/dev/null &
	local pid=$!
	for _ in $(seq 15); do
		sleep 0.1
		count=$(overlay_rects | grep -cxF "$want" || true)
		((count == 2)) && break
	done
	check "preview draws a second overlay over the focused window" 2 "$count"
	# `pkill -USR1 glimmer`, meant for the daemon, reaches previews too.
	kill -USR1 "$pid" 2>/dev/null || true
	sleep 0.1
	check "SIGUSR1 leaves a preview running" yes "$(kill -0 "$pid" 2>/dev/null && echo yes || echo no)"
	if wait "$pid"; then
		check "preview exits after its duration" 0 0
	else
		check "preview exits after its duration" 0 "$?"
	fi
	check "preview's overlay is gone, glimmer's stays" 1 "$(overlay_rects | grep -cxF "$want" || true)"
}

# Theme and rules edits reach the running glimmer without a restart.
reload_round() {
	local from real=$conf/styles/real.css
	from=$(wc -l <"$log")
	# Saved the way vim does: a new file renamed over the old one.
	{ cat "$real"; printf '\n#label { color: #fabd2f; }\n'; } >"$real.new"
	mv "$real.new" "$real"
	check_logged "editing the linked theme reloads it" "$from" 'reloaded the theme from'

	from=$(wc -l <"$log")
	printf '#box { border-color: ; nonsense\n' >>"$real"
	check_logged "broken CSS keeps the previous theme" "$from" 'keeping the previous theme: .*invalid CSS'

	from=$(wc -l <"$log")
	cat >>"$rules" <<'EOF'

[[rule]]
instance = "^probe-1$"
add = "reloaded"
EOF
	check_logged "editing the rules reloads them" "$from" 'reloaded 2 rule\(s\)'
	i3 '[instance="^probe-2$"] focus'
	from=$(wc -l <"$log")
	i3 '[instance="^probe-1$"] focus'
	check_logged "the new rule applies at the next focus" "$from" \
		'create overlay .* classes \[.*"reloaded"\]$'

	from=$(wc -l <"$log")
	kill -USR1 "$glimmer_pid"
	check_logged "SIGUSR1 reloads theme and rules" "$from" 'SIGUSR1: reloading'

	# glimmer-themes' Alt+Return (kb-custom-1, exit 10) relinks theme.css;
	# the daemon follows the new link. rofi is a stub picking the first theme.
	local stub=$conf_root/rofi
	printf '#!/bin/sh\ncat >/dev/null\necho 0\nexit 10\n' >"$stub"
	chmod +x "$stub"
	cp "$styles" "$conf/styles/another.css"
	from=$(wc -l <"$log")
	ROFI=$stub GLIMMER=true XDG_CONFIG_HOME=$conf_root GLIMMER_THEME_DIRS=$conf/styles \
		"${BASH_SOURCE[0]%/*}/../scripts/glimmer-themes" --once
	check "glimmer-themes makes the pick active" "styles/another.css" "$(readlink "$conf/theme.css")"
	check_logged "the daemon reloads the newly active theme" "$from" 'reloaded the theme from'

	# The theme's directory deleted and re-created, as a dotfiles checkout
	# may do: watched again (through its parent) once it is back.
	local saved
	saved=$(<"$conf/styles/another.css")
	rm -rf "$conf/styles"
	sleep 0.5
	from=$(wc -l <"$log")
	mkdir "$conf/styles"
	printf '%s\n' "$saved" >"$conf/styles/another.css"
	check_logged "a re-created theme directory is watched again" "$from" 'reloaded the theme from'
	from=$(wc -l <"$log")
	printf '\n#label { color: #83a598; }\n' >>"$conf/styles/another.css"
	check_logged "edits in it reload the theme" "$from" 'reloaded the theme from'
}

# With --linger, the outgoing overlay stays beside the new one, then goes.
linger_round() {
	local want_old want_new from
	i3 '[instance="^probe-1$"] focus'
	want_old=$(focused_rect)
	expect_overlay "$want_old" >/dev/null
	sleep "$(awk -v ms="$linger_ms" 'BEGIN { print ms / 1000 + 0.1 }')"
	from=$(wc -l <"$log")
	i3 '[instance="^probe-2$"] focus'
	want_new=$(focused_rect)
	sleep 0.2
	check "leaving overlay stays during the linger" \
		"$(printf '%s\n%s' "$want_old" "$want_new" | sort)" "$(overlay_rects | sort)"
	sleep "$(awk -v ms="$linger_ms" 'BEGIN { print ms / 1000 + 0.4 }')"
	check "leaving overlay is gone after the linger" "$want_new" "$(overlay_rects)"

	# Focused again during its linger: one fresh overlay, not a second one
	# over the leaving one.
	i3 '[instance="^probe-1$"] focus'
	sleep 0.1
	i3 '[instance="^probe-2$"] focus'
	sleep 0.1
	i3 '[instance="^probe-1$"] focus'
	sleep 0.2
	check "refocused during the linger: one overlay on it" \
		"$(printf '%s\n%s' "$want_old" "$want_new" | sort)" "$(overlay_rects | sort)"
	sleep "$(awk -v ms="$linger_ms" 'BEGIN { print ms / 1000 + 0.4 }')"

	# A window closed while its overlay lingers takes the overlay with it.
	# It lives on workspace 3, so the probe windows keep their layout.
	local tmp
	i3 'workspace 3'
	xterm -name probe-tmp -e sleep infinity &
	tmp=$!
	pids+=("$tmp")
	for _ in $(seq 50); do
		[[ $(focused_rect) != "$want_old" && $(i3-msg -s "$I3SOCK" -t get_tree) == *'"instance":"probe-tmp"'* ]] && break
		sleep 0.1
	done
	expect_overlay "$(focused_rect)" >/dev/null
	i3 '[instance="^probe-1$"] focus'
	sleep 0.1
	kill "$tmp"
	sleep 0.3
	check "closed during the linger: its overlay goes at once" "$want_old" "$(overlay_rects)"
}

# skip rules: a skipped window gets no overlay, and focusing it lets the
# others go; a window that goes fullscreen under a fullscreen rule loses its
# overlay.
skip_round() {
	local saved from want
	saved=$(<"$rules")
	from=$(wc -l <"$log")
	cat >>"$rules" <<'EOF'

[[rule]]
fullscreen = true
skip = true

[[rule]]
instance = "^probe-2$"
skip = true
EOF
	check_logged "skip rules load" "$from" 'reloaded [0-9]+ rule\(s\)'

	i3 '[instance="^probe-1$"] focus'
	want=$(focused_rect)
	expect_overlay "$want" >/dev/null
	i3 '[instance="^probe-2$"] focus'
	sleep 0.3
	# --linger keeps probe-1's overlay a moment; then nothing.
	sleep "$(awk -v ms="$linger_ms" 'BEGIN { print ms / 1000 + 0.3 }')"
	check "focusing a skipped window: no overlay" "" "$(overlay_rects)"

	i3 '[instance="^probe-1$"] focus'
	want=$(focused_rect)
	check "back on a window that isn't skipped: overlay" "$want" "$(expect_overlay "$want")"
	i3 'fullscreen enable'
	sleep "$(awk -v ms="$linger_ms" 'BEGIN { print ms / 1000 + 0.3 }')"
	check "gone fullscreen under a skip rule: no overlay" "" "$(overlay_rects)"
	i3 'fullscreen disable'
	want=$(focused_rect)
	check "left fullscreen: overlay back" "$want" "$(expect_overlay "$want")"

	from=$(wc -l <"$log")
	printf '%s\n' "$saved" >"$rules"
	check_logged "rules restored" "$from" 'reloaded [0-9]+ rule\(s\)'
}

# Toggling floating moves the window; the overlay follows.
floating_round() {
	local want
	i3 '[instance="^probe-1$"] focus'
	expect_overlay "$(focused_rect)" >/dev/null
	i3 'floating enable'
	sleep 0.2
	want=$(focused_rect)
	check "floating enabled: overlay follows the window" "$want" "$(expect_overlay "$want")"
	# i3 sends no window event for a resize: glimmer re-reads the tree while
	# an overlay is up.
	i3 'resize set 600 px 400 px'
	sleep 0.3
	want=$(focused_rect)
	check "resized without an event: overlay follows" "$want" "$(expect_overlay "$want")"
	i3 'floating disable'
	sleep 0.2
	want=$(focused_rect)
	check "floating disabled: overlay back on the tile" "$want" "$(expect_overlay "$want")"
}

# A monitor unplugged and plugged back while glimmer runs: GTK's monitor
# list changes under it, and overlays must still land on the focused window.
hotplug_round() {
	local before want
	# "--output NAME --mode WxH --pos XxY" for both outputs, to plug back with.
	before=$(xrandr --query | awk '$2 == "connected" { for (i = 3; i <= NF; i++) if ($i ~ /^[0-9]+x[0-9]+\+/) {
		split($i, g, /[x+]/); printf "--output %s --mode %sx%s --pos %sx%s ", $1, g[1], g[2], g[3], g[4]; break } }')
	xrandr --output DUMMY1 --off
	sleep 0.5
	i3 '[instance="^probe-1$"] focus'
	i3 '[instance="^probe-2$"] focus'
	want=$(focused_rect)
	check "DUMMY1 unplugged: overlay on its window, moved to DUMMY0" "$want" "$(expect_overlay "$want")"

	# Both outputs: unplugging DUMMY1 can move DUMMY0 (to 0,0 in the left
	# layout), and DUMMY1 put back on top of it would be a clone to i3.
	# shellcheck disable=SC2086 # option words
	xrandr $before
	# i3 takes a moment to see the output again; moving a workspace to it
	# before then fails.
	for _ in $(seq 50); do
		i3-msg -s "$I3SOCK" -t get_outputs | python3 -c '
import json, sys
sys.exit(0 if any(o["name"] == "DUMMY1" and o["active"] for o in json.load(sys.stdin)) else 1)' && break
		sleep 0.1
	done
	i3 'workspace 2; move workspace to output DUMMY1'
	i3 '[instance="^probe-1$"] focus'
	i3 '[instance="^probe-2$"] focus'
	want=$(focused_rect)
	check "DUMMY1 plugged back: overlay on DUMMY1" "$want" "$(expect_overlay "$want")"
	check "X lists both monitors again" 2 "$(xrandr --listmonitors | awk 'NR == 1 { print $2 }')"
}

# One glimmer per display: a second exits naming the first; --replace takes
# over from it.
instance_round() {
	local out status=0 from new want
	out=$(NO_AT_BRIDGE=1 timeout 10 "$glimmer" --styles "$conf/theme.css" --rules "$rules" 2>&1) || status=$?
	check "a second glimmer on the display exits 1" 1 "$status"
	check "it names the running one" yes \
		"$(grep -q "already running on this display (pid $glimmer_pid)" <<<"$out" && echo yes || echo no)"
	# --log: the error goes to the file too, timestamped, for a glimmer
	# started by i3 with nowhere to show stderr.
	NO_AT_BRIDGE=1 timeout 10 "$glimmer" --styles "$conf/theme.css" --log "$conf_root/glimmer.log" \
		>/dev/null 2>&1 || true
	check "--log: the error is in the file, timestamped" yes \
		"$(grep -qE '^\[[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9:.]+Z ERROR glimmer\] glimmer is already running' \
			"$conf_root/glimmer.log" && echo yes || echo no)"

	from=$(grep -c 'connected to i3' "$log")
	NO_AT_BRIDGE=1 GLIMMER_DISMOUNT_MS=10000 RUST_LOG=${PROBE_LOG:-glimmer=debug} \
		"$glimmer" --styles "$conf/theme.css" --rules "$rules" --replace 2>>"$log" &
	new=$!
	pids+=("$new")
	for _ in $(seq 50); do
		kill -0 "$glimmer_pid" 2>/dev/null || break
		sleep 0.1
	done
	check "--replace: the running glimmer exits" gone \
		"$(kill -0 "$glimmer_pid" 2>/dev/null && echo running || echo gone)"
	wait_connected $((from + 1))
	glimmer_pid=$new
	i3 '[instance="^probe-1$"] focus'
	i3 '[instance="^probe-2$"] focus'
	want=$(focused_rect)
	check "--replace: the new glimmer draws the overlay" "$want" "$(expect_overlay "$want")"
}

compositor_round() {
	local harness=tools/nested-i3.sh want
	i3 '[instance="^probe-1$"] focus'
	want=$(focused_rect)
	check "compositor running, workspace 1" "$want" "$(expect_overlay "$want")"

	"$harness" picom-stop "$GLIMMER_HARNESS"
	wait_logged 'compositor stopped' || true
	check "compositor stopped, overlay removed" "" "$(expect_overlay "")"

	i3 '[instance="^probe-2$"] focus'
	sleep 0.5
	check "compositor stopped, focus moved: nothing drawn" "" "$(overlay_rects)"

	want=$(focused_rect)
	"$harness" picom-start "$GLIMMER_HARNESS"
	check "compositor started: overlay drawn without a new focus" "$want" "$(expect_overlay "$want")"

	# Restarted under a shown overlay (as when reloading picom's config):
	# the overlay comes back without a new focus.
	"$harness" picom-stop "$GLIMMER_HARNESS"
	check "compositor restarted: overlay hidden while it is down" "" "$(expect_overlay "")"
	"$harness" picom-start "$GLIMMER_HARNESS"
	check "compositor restarted: overlay drawn again" "$want" "$(expect_overlay "$want")"
}

wait_connected 1
monitors=$(grep -o 'GTK sees .*' "$log" || true)
if [[ $monitors == "GTK sees ${EXPECT_MONITORS:-2} monitor(s)"* ]]; then
	printf 'ok   %s\n' "$monitors"
else
	printf 'FAIL expected GTK to see %s monitors, glimmer logged: %s\n' "${EXPECT_MONITORS:-2}" "${monitors:-nothing}"
	failed=1
fi
check_round "first connection"

i3-msg -s "$I3SOCK" restart >/dev/null 2>&1 || true
wait_connected 2
check_round "after i3 restart"

empty_workspace_round
rules_round
preview_round
reload_round
linger_round
skip_round
floating_round
hotplug_round

if [[ -n ${GLIMMER_HARNESS:-} ]]; then
	compositor_round
instance_round
fi

if ((failed)); then
	printf 'glimmer log:\n'
	cat "$log"
fi
rm -rf "$log" "$conf_root"
exit "$failed"
