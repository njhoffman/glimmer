#!/usr/bin/env bats
# Tests for scripts/install-deps.sh. Every external command the script can run
# is a stub in $STUBS, and the script runs with PATH set to that directory only,
# so nothing on the host is queried or installed.

setup() {
	SCRIPT="$BATS_TEST_DIRNAME/../scripts/install-deps.sh"
	STUBS="$BATS_TEST_TMPDIR/bin"
	LOG="$BATS_TEST_TMPDIR/calls.log"
	ROOT="$BATS_TEST_TMPDIR/root"
	mkdir -p "$STUBS" "$ROOT"
	: >"$LOG"

	# A working toolchain with GTK missing; tests remove or add stubs from here.
	stub cargo
	stub cc
	stub sudo 'exec "$@"'
	stub pkg-config '[[ -e "'"$BATS_TEST_TMPDIR"'/gtk-installed" ]]'
}

# stub NAME [BODY]: a command that logs its name and arguments, then runs BODY.
stub() {
	cat >"$STUBS/$1" <<EOF
#!/bin/bash
echo "$1 \$*" >>"$LOG"
${2:-exit 0}
EOF
	chmod +x "$STUBS/$1"
}

# Every test tool --dev looks for, present.
dev_tools_present() {
	local t
	for t in picom i3 xterm xwininfo xdpyinfo xrandr python3 bats shellcheck just; do
		stub "$t"
	done
	mkdir -p "$ROOT/usr/lib/xorg/modules/drivers"
	printf '#!/bin/sh\n' >"$ROOT/usr/lib/xorg/Xorg"
	chmod +x "$ROOT/usr/lib/xorg/Xorg"
	: >"$ROOT/usr/lib/xorg/modules/drivers/dummy_drv.so"
}

# A package manager stub whose install makes gtk+-3.0 visible to pkg-config.
package_manager() {
	stub "$1" '/usr/bin/touch "'"$BATS_TEST_TMPDIR"'/gtk-installed"'
}

run_script() {
	run env PATH="$STUBS" GLIMMER_DEPS_ROOT="$ROOT" /bin/bash "$SCRIPT" "$@"
}

installs() {
	grep -v '^pkg-config ' "$LOG" || true
}

@test "does nothing when every dependency is present" {
	touch "$BATS_TEST_TMPDIR/gtk-installed"
	package_manager apt-get

	run_script

	[ "$status" -eq 0 ]
	[[ "$output" == *"all build dependencies are present"* ]]
	[ -z "$(installs)" ]
}

@test "--check lists what is missing and installs nothing" {
	package_manager apt-get
	rm "$STUBS/cc"

	run_script --check

	[ "$status" -eq 1 ]
	[[ "$output" == *"GTK 3 development files"* ]]
	[[ "$output" == *"a C compiler (cc)"* ]]
	[ -z "$(installs)" ]
}

@test "apt: updates the index, then installs GTK, pkg-config and build-essential" {
	package_manager apt-get

	run_script

	[ "$status" -eq 0 ]
	[ "$(installs)" = "sudo apt-get update
apt-get update
sudo apt-get install -y libgtk-3-dev pkg-config build-essential
apt-get install -y libgtk-3-dev pkg-config build-essential" ]
	[[ "$output" == *"dependencies installed"* ]]
}

@test "dnf: installs gtk3-devel" {
	package_manager dnf

	run_script

	[ "$status" -eq 0 ]
	grep -qx 'sudo dnf install -y gtk3-devel pkgconf-pkg-config gcc' "$LOG"
}

@test "pacman: installs gtk3 without prompting" {
	package_manager pacman

	run_script

	[ "$status" -eq 0 ]
	grep -qx 'sudo pacman -S --needed --noconfirm gtk3 pkgconf gcc' "$LOG"
}

@test "zypper: installs gtk3-devel non-interactively" {
	package_manager zypper

	run_script

	[ "$status" -eq 0 ]
	grep -qx 'sudo zypper --non-interactive install gtk3-devel pkg-config gcc' "$LOG"
}

@test "prefers apt-get when several package managers exist" {
	package_manager apt-get
	package_manager dnf

	run_script

	[ "$status" -eq 0 ]
	run grep -q '^dnf' "$LOG"
	[ "$status" -ne 0 ]
}

@test "installs when pkg-config itself is missing" {
	rm "$STUBS/pkg-config"
	# apt provides pkg-config, which then finds GTK.
	stub apt-get 'printf "#!/bin/bash\nexit 0\n" >"'"$STUBS"'/pkg-config"; /bin/chmod +x "'"$STUBS"'/pkg-config"'

	run_script

	[ "$status" -eq 0 ]
	[[ "$output" == *"missing: pkg-config"* ]]
	grep -q '^sudo apt-get install' "$LOG"
}

@test "fails with guidance when no supported package manager exists" {
	run_script

	[ "$status" -eq 1 ]
	[[ "$output" == *"no supported package manager"* ]]
}

@test "fails with the command to run when sudo is unavailable" {
	package_manager apt-get
	rm "$STUBS/sudo"

	run_script

	[ "$status" -eq 1 ]
	[[ "$output" == *"apt-get install -y libgtk-3-dev"* ]]
	[ -z "$(installs)" ]
}

@test "fails with a rustup hint when cargo is missing" {
	rm "$STUBS/cargo"
	touch "$BATS_TEST_TMPDIR/gtk-installed"

	run_script

	[ "$status" -eq 1 ]
	[[ "$output" == *"https://rustup.rs"* ]]
	[ -z "$(installs)" ]
}

@test "--check lists cargo with the other missing dependencies" {
	rm "$STUBS/cargo"

	run_script --check

	[ "$status" -eq 1 ]
	[[ "$output" == *"gtk+-3.0"* || "$output" == *"GTK"* ]]
	[[ "$output" == *"cargo (install a Rust toolchain from https://rustup.rs)"* ]]
}

@test "installs the system packages, then still fails on missing cargo" {
	rm "$STUBS/cargo"
	stub apt-get ': >"'"$BATS_TEST_TMPDIR"'/gtk-installed"'

	run_script

	[ "$status" -eq 1 ]
	[[ "$(installs)" == *libgtk-3-dev* ]]
	[[ "$output" == *"still missing: cargo"* ]]
}

@test "fails when GTK is still missing after installing" {
	stub apt-get

	run_script

	[ "$status" -eq 1 ]
	[[ "$output" == *"still cannot find gtk+-3.0"* ]]
}

@test "rejects unknown arguments" {
	run_script --frobnicate

	[ "$status" -eq 2 ]
}

@test "--dev does nothing when the build and test dependencies are present" {
	touch "$BATS_TEST_TMPDIR/gtk-installed"
	dev_tools_present
	package_manager apt-get

	run_script --dev

	[ "$status" -eq 0 ]
	[[ "$output" == *"all build and test dependencies are present"* ]]
	[ -z "$(installs)" ]
}

@test "--dev --check lists the missing test tools and installs nothing" {
	touch "$BATS_TEST_TMPDIR/gtk-installed"
	package_manager apt-get

	run_script --dev --check

	[ "$status" -eq 1 ]
	[[ "$output" == *"Xorg server"* ]]
	[[ "$output" == *"Xorg dummy video driver"* ]]
	[[ "$output" == *"xwininfo, xdpyinfo"* ]]
	[ -z "$(installs)" ]
}

@test "--dev installs only the packages for missing tools" {
	touch "$BATS_TEST_TMPDIR/gtk-installed"
	dev_tools_present
	rm "$ROOT/usr/lib/xorg/modules/drivers/dummy_drv.so" "$STUBS/xrandr"
	package_manager apt-get

	run_script --dev

	[ "$status" -eq 0 ]
	grep -qx 'sudo apt-get install -y xserver-xorg-video-dummy x11-xserver-utils' "$LOG"
}

@test "--dev installs build and test packages together" {
	dev_tools_present
	rm "$STUBS/picom"
	package_manager apt-get

	run_script --dev

	[ "$status" -eq 0 ]
	grep -qx 'sudo apt-get install -y libgtk-3-dev pkg-config build-essential picom' "$LOG"
}

@test "--dev refuses package managers other than apt" {
	touch "$BATS_TEST_TMPDIR/gtk-installed"
	package_manager dnf

	run_script --dev

	[ "$status" -eq 1 ]
	[[ "$output" == *"--dev installs packages with apt only"* ]]
	[ -z "$(installs)" ]
}
