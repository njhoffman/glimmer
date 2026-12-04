#!/usr/bin/env bash
# Check where glimmer draws its overlay, inside a session from nested-i3.sh.
# Opens one xterm per workspace (1 on the left output, 2 on the right), starts
# GLIMMER (a built binary), focuses each xterm in turn and compares the
# overlay's X geometry with the rect i3 reports for the focused window. Then
# restarts i3 in place and checks again, since glimmer must reconnect.
#
# usage: tools/probe-overlay.sh GLIMMER STYLES    (DISPLAY and I3SOCK from nested-i3.sh)
# Prints one line per check and exits 1 if any overlay is misplaced or missing.
set -euo pipefail

glimmer=$1
styles=$2
: "${DISPLAY:?run inside nested-i3.sh (source its env file)}"
: "${I3SOCK:?run inside nested-i3.sh (source its env file)}"

i3() { i3-msg -s "$I3SOCK" "$@" >/dev/null; }

# Rect of the focused window, as "x y width height".
focused_rect() {
	i3-msg -s "$I3SOCK" -t get_tree | python3 -c '
import json, sys
def walk(n):
    if n.get("focused"):
        return n
    for c in n.get("nodes", []) + n.get("floating_nodes", []):
        f = walk(c)
        if f:
            return f
r = walk(json.load(sys.stdin))["rect"]
print(r["x"], r["y"], r["width"], r["height"])'
}

# Geometry of glimmer's overlay windows, as "x y width height" lines.
overlay_rects() {
	xwininfo -root -tree | awk '/"__GLIMMER_WINDOW__"/ {
		for (i = 1; i <= NF; i++) if ($i ~ /^[0-9]+x[0-9]+\+-?[0-9]+\+-?[0-9]+$/) g = $i
		split(g, a, /[x+]/); print a[3], a[4], a[1], a[2] }'
}

pids=()
# shellcheck disable=SC2329 # run by the EXIT trap
cleanup() { kill "${pids[@]}" 2>/dev/null || true; }
trap cleanup EXIT

for ws in 1 2; do
	i3 workspace "$ws"
	xterm -name "probe-$ws" &
	pids+=($!)
	for _ in $(seq 50); do
		[[ $(i3-msg -s "$I3SOCK" -t get_tree) == *'"instance":"probe-'$ws'"'* ]] && break
		sleep 0.1
	done
done

NO_AT_BRIDGE=1 "$glimmer" --styles "$styles" &
pids+=($!)
sleep 1

failed=0
check_round() { # label
	for ws in 1 2 1 2; do
		i3 "[instance=\"^probe-$ws\$\"] focus"
		sleep 0.5
		want=$(focused_rect)
		got=$(overlay_rects)
		if [[ $got == "$want" ]]; then
			printf 'ok   %s, workspace %s: overlay at %s\n' "$1" "$ws" "$got"
		else
			printf 'FAIL %s, workspace %s: window at %s, overlay at %s\n' "$1" "$ws" "$want" "${got:-<none>}"
			failed=1
		fi
	done
}

check_round "first connection"

i3-msg -s "$I3SOCK" restart >/dev/null 2>&1 || true
for _ in $(seq 50); do
	sleep 0.2
	i3-msg -s "$I3SOCK" -t get_version >/dev/null 2>&1 && break
done
sleep 1.5 # longer than glimmer's first reconnect delays
check_round "after i3 restart"

exit "$failed"
