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
