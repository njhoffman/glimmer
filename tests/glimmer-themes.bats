#!/usr/bin/env bats
# scripts/glimmer-themes with rofi and glimmer replaced by stubs. The rofi
# stub answers each menu from $ANSWERS ("STATUS INDEX" lines, in order) and
# logs its arguments and the menu it was given.

SCRIPT="$BATS_TEST_DIRNAME/../scripts/glimmer-themes"

setup() {
	STUBS="$BATS_TEST_TMPDIR/stubs"
	THEMES="$BATS_TEST_TMPDIR/themes"
	LOG="$BATS_TEST_TMPDIR/calls.log"
	ANSWERS="$BATS_TEST_TMPDIR/answers"
	mkdir -p "$STUBS" "$THEMES"
	: >"$LOG"
	: >"$ANSWERS"

	cat >"$STUBS/rofi" <<'EOF'
#!/usr/bin/env bash
if [[ $1 == -e ]]; then
	printf 'rofi-error %s\n' "$2" >>"$LOG"
	# What theme.css is while the message is up, when a test asks.
	if [[ -n ${ACTIVE:-} ]]; then
		if [[ -L $ACTIVE ]]; then echo "active-during-message link" >>"$LOG"
		elif [[ -e $ACTIVE ]]; then echo "active-during-message file" >>"$LOG"
		else echo "active-during-message missing" >>"$LOG"; fi
	fi
	exit 0
fi
printf 'rofi %s\n' "$*" >>"$LOG"
while IFS= read -r line; do printf 'menu %s\n' "$line" >>"$LOG"; done
n=$(($(cat "$ANSWERS.n" 2>/dev/null || echo 0) + 1))
echo "$n" >"$ANSWERS.n"
read -r status index < <(sed -n "${n}p" "$ANSWERS")
[[ -n ${status:-} ]] || exit 1
printf '%s\n' "$index"
exit "$status"
EOF
	cat >"$STUBS/glimmer" <<'EOF'
#!/usr/bin/env bash
printf 'glimmer %s\n' "$*" >>"$LOG"
if [[ ${*: -1} == *bad.css ]]; then
	echo "dbind-WARNING: noise" >&2
	echo "glimmer: ${*: -1}: invalid CSS: bad.css:1:2: oops" >&2
	exit 1
fi
EOF
	chmod +x "$STUBS/rofi" "$STUBS/glimmer"
	export LOG ANSWERS
}

run_script() {
	run env GLIMMER="$STUBS/glimmer" ROFI="$STUBS/rofi" GLIMMER_THEME_DIRS="$THEMES" \
		XDG_CONFIG_HOME="$BATS_TEST_TMPDIR/config" \
		/bin/bash "$SCRIPT" "$@"
}

themes() { for t in "$@"; do : >"$THEMES/$t.css"; done; }

answers() { printf '%s\n' "$@" >"$ANSWERS"; }

@test "lists the themes by name and previews the picked one" {
	themes flash example
	answers "0 1"

	run_script --once

	[ "$status" -eq 0 ]
	grep -q '^menu example ' "$LOG"
	grep -q '^menu flash ' "$LOG"
	grep -qx "glimmer preview $THEMES/flash.css" "$LOG"
}

@test "reopens on the previewed theme until Esc" {
	themes a b c
	answers "0 2" "0 0" "1 x"

	run_script

	[ "$status" -eq 0 ]
	[ "$(grep -c '^glimmer preview' "$LOG")" -eq 2 ]
	grep -q '^rofi .*-selected-row 0$' "$LOG"
	grep -q '^rofi .*-selected-row 2$' "$LOG"
	sed -n 's/^glimmer preview //p' "$LOG" | paste -sd' ' | grep -qx "$THEMES/c.css $THEMES/a.css"
}

@test "Esc right away previews nothing" {
	themes a
	answers "1 x"

	run_script

	[ "$status" -eq 0 ]
	! grep -q '^glimmer' "$LOG"
}

@test "passes options after -- to glimmer preview" {
	themes a
	answers "0 0"

	run_script --once -- --duration 4000

	grep -qx "glimmer preview --duration 4000 $THEMES/a.css" "$LOG"
}

@test "shows glimmer's error in rofi without GTK's warnings" {
	themes bad
	answers "0 0"

	run_script --once

	[ "$status" -eq 0 ]
	grep -qx "rofi-error $THEMES/bad.css: invalid CSS: bad.css:1:2: oops" "$LOG"
}

@test "says so when there are no themes" {
	answers "0 0"

	run_script --once

	[ "$status" -eq 1 ]
	grep -q "^rofi-error glimmer-themes: no \*.css themes in $THEMES" "$LOG"
}

@test "ignores files that are not themes and missing directories" {
	themes a
	: >"$THEMES/notes.txt"
	answers "0 0"

	run env GLIMMER="$STUBS/glimmer" ROFI="$STUBS/rofi" \
		GLIMMER_THEME_DIRS="$BATS_TEST_TMPDIR/missing:$THEMES" /bin/bash "$SCRIPT" --once

	[ "$status" -eq 0 ]
	[ "$(grep -c '^menu ' "$LOG")" -eq 1 ]
}

@test "rejects unknown arguments" {
	run_script --bogus

	[ "$status" -eq 2 ]
	[[ "$output" == *"unknown argument: --bogus"* ]]
}

@test "by default lists ~/.config/glimmer and its themes/ and styles/" {
	config="$BATS_TEST_TMPDIR/config"
	mkdir -p "$config/glimmer/themes" "$config/glimmer/styles"
	: >"$config/glimmer/theme.css"
	: >"$config/glimmer/themes/one.css"
	: >"$config/glimmer/styles/two.css"
	answers "1 x"

	run env GLIMMER="$STUBS/glimmer" ROFI="$STUBS/rofi" XDG_CONFIG_HOME="$config" \
		/bin/bash "$SCRIPT" --once

	[ "$status" -eq 0 ]
	grep -q '^menu theme ' "$LOG"
	grep -q '^menu one ' "$LOG"
	grep -q '^menu two ' "$LOG"
}

@test "Alt+Return makes the pick the active theme, then previews it" {
	themes flash example
	answers "10 1"

	run_script --once

	[ "$status" -eq 0 ]
	grep -q -- "-kb-custom-1 Alt+Return" "$LOG"
	active="$BATS_TEST_TMPDIR/config/glimmer/theme.css"
	[ -L "$active" ]
	[ "$(readlink "$active")" = "$THEMES/flash.css" ]
	grep -qx "glimmer preview $THEMES/flash.css" "$LOG"
}

@test "a theme under the config dir is linked relatively" {
	config="$BATS_TEST_TMPDIR/config/glimmer"
	mkdir -p "$config/styles"
	: >"$config/styles/blue.css"
	answers "10 0"

	run env GLIMMER="$STUBS/glimmer" ROFI="$STUBS/rofi" XDG_CONFIG_HOME="$BATS_TEST_TMPDIR/config" \
		GLIMMER_THEME_DIRS="$config/styles" /bin/bash "$SCRIPT" --once

	[ "$status" -eq 0 ]
	[ "$(readlink "$config/theme.css")" = "styles/blue.css" ]
}

@test "a regular theme.css is kept in styles/ before switching" {
	config="$BATS_TEST_TMPDIR/config/glimmer"
	mkdir -p "$config/styles"
	echo "mine" >"$config/theme.css"
	echo "older" >"$config/styles/previous-theme.css"
	themes flash
	answers "10 0"

	ACTIVE="$config/theme.css" run_script --once

	[ "$status" -eq 0 ]
	[ -L "$config/theme.css" ]
	[ "$(cat "$config/styles/previous-theme-2.css")" = "mine" ]
	[ "$(cat "$config/styles/previous-theme.css")" = "older" ]
	grep -q "^rofi-error .*theme.css was a file: kept as .*previous-theme-2.css" "$LOG"
	# Linked before the message, so theme.css is never missing.
	grep -qx "active-during-message link" "$LOG"
}

@test "the active theme is marked, and picking it again changes nothing" {
	themes flash example
	mkdir -p "$BATS_TEST_TMPDIR/config/glimmer"
	ln -s "$THEMES/flash.css" "$BATS_TEST_TMPDIR/config/glimmer/theme.css"
	answers "10 1"

	run_script --once

	[ "$status" -eq 0 ]
	grep -q '^menu flash .*(active)$' "$LOG"
	! grep -q '^menu example .*(active)$' "$LOG"
	grep -q '^rofi-error flash.css is already the active theme' "$LOG"
	[ "$(readlink "$BATS_TEST_TMPDIR/config/glimmer/theme.css")" = "$THEMES/flash.css" ]
}

@test "the menu is relabelled after switching" {
	themes flash example
	answers "10 0" "1 x"

	run_script

	[ "$status" -eq 0 ]
	[ "$(grep -c '^menu example .*(active)$' "$LOG")" -eq 1 ]
}
