#!/usr/bin/env bash
# Long-running check for leaks: switches focus COUNT times between two
# xterms while glimmer runs, then compares glimmer's memory and the X
# windows it owns with the same numbers after a warm-up. Every focus creates
# and destroys a GTK window, so a leak per overlay shows up here long before
# it would in a day of use.
#
# usage: tools/soak.sh GLIMMER THEME [COUNT]   (default COUNT: 2000)
# Runs inside the headless harness (`just soak` starts it); needs DISPLAY and
# I3SOCK. Fails if RSS grows by more than SOAK_MAX_GROWTH_KB (default 8192)
# or glimmer is left with more X windows than after the warm-up.
set -euo pipefail

glimmer=$1
theme=$2
count=${3:-2000}
max_growth=${SOAK_MAX_GROWTH_KB:-8192}
warmup=200

i3() { i3-msg -s "$I3SOCK" "$@" >/dev/null; }

pids=()
# shellcheck disable=SC2329 # run by the EXIT trap
cleanup() { kill "${pids[@]}" 2>/dev/null || true; }
trap cleanup EXIT

for ws in 1 2; do
	i3 workspace "$ws"
	xterm -name "soak-$ws" -e sleep infinity &
	pids+=($!)
	for _ in $(seq 50); do
		[[ $(i3-msg -s "$I3SOCK" -t get_tree) == *'"instance":"soak-'$ws'"'* ]] && break
		sleep 0.1
	done
done

run=$(mktemp -d)
log=$run/glimmer.log
export XDG_RUNTIME_DIR=$run
NO_AT_BRIDGE=1 "$glimmer" --styles "$theme" --rules /dev/null --linger 50 2>"$log" &
glimmer_pid=$!
pids+=("$glimmer_pid")
for _ in $(seq 100); do
	grep -q 'connected to i3' "$log" && break
	sleep 0.1
done

rss_kb() { awk '/^VmRSS:/ { print $2 }' "/proc/$glimmer_pid/status"; }
overlays() { { xwininfo -root -tree 2>/dev/null || true; } | grep -c '"__GLIMMER_WINDOW__"' || true; }
switch() { # n
	local i
	for ((i = 0; i < $1; i++)); do
		i3 "[instance=\"^soak-$((i % 2 + 1))\$\"] focus"
		sleep 0.01
	done
}
# Lets lingering and expiring overlays go before counting.
settle() { sleep 2.5; }

switch "$warmup"
settle
rss_before=$(rss_kb)
windows_before=$(overlays)

start=$SECONDS
switch "$count"
settle
rss_after=$(rss_kb)
windows_after=$(overlays)
kill -0 "$glimmer_pid" 2>/dev/null || {
	printf 'FAIL glimmer exited during the soak; its log:\n'
	cat "$log"
	exit 1
}

growth=$((rss_after - rss_before))
printf 'soak: %d focus changes in %ds\n' "$count" "$((SECONDS - start))"
printf 'soak: RSS %d kB -> %d kB (%+d kB, limit %d kB)\n' "$rss_before" "$rss_after" "$growth" "$max_growth"
printf 'soak: glimmer windows %d -> %d\n' "$windows_before" "$windows_after"

failed=0
if ((growth > max_growth)); then
	printf 'FAIL RSS grew by %d kB over %d focus changes\n' "$growth" "$count"
	failed=1
fi
if ((windows_after > windows_before)); then
	printf 'FAIL glimmer keeps %d X windows, %d after the warm-up\n' "$windows_after" "$windows_before"
	failed=1
fi
if grep -qE 'WARN|ERROR|panicked' "$log"; then
	printf 'FAIL glimmer logged warnings or errors:\n'
	grep -E 'WARN|ERROR|panicked' "$log" | sort | uniq -c | head
	failed=1
fi
((failed)) || printf 'ok   no growth beyond the limit, no windows left behind\n'
rm -rf "$run"
exit "$failed"
