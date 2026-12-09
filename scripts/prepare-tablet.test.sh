#!/usr/bin/env bash
# Tests for scripts/prepare-tablet.sh, the script that prepares an Android tablet to hand to a
# business. A fake `adb` first in PATH answers the way a tablet does and logs every call, so each
# case checks what the script asked the tablet to do and where it stopped.
#
# Run:  scripts/prepare-tablet.test.sh
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SCRIPT="$ROOT/scripts/prepare-tablet.sh"

pass=0
fail=0
ok()  { printf '  \033[32m✓\033[0m %s\n' "$1"; pass=$((pass + 1)); }
bad() { printf '  \033[31m✗\033[0m %s\n     %s\n' "$1" "$2"; fail=$((fail + 1)); }

tmp_dir=$(mktemp -d "${TMPDIR:-/tmp}/erplora-prepare-tablet-test.XXXXXX")
trap 'rm -rf "$tmp_dir"' EXIT
mkdir -p "$tmp_dir/bin"
APK="$tmp_dir/erplora.apk"
: > "$APK"

# The fake tablet. FAKE_* variables change its answers; FAKE_CR adds the `\r` older adb versions
# put at the end of every line of `adb shell`.
cat > "$tmp_dir/bin/adb" <<'FAKE'
#!/usr/bin/env bash
echo "$*" >> "$FAKE_LOG"
cr=${FAKE_CR:+$'\r'}
case "$*" in
    get-state) echo "${FAKE_STATE:-device}"; exit "${FAKE_STATE_EXIT:-0}" ;;
    "install -r "*) printf 'Performing Streamed Install\n%s\n' "${FAKE_INSTALL:-Success}"; exit "${FAKE_INSTALL_EXIT:-0}" ;;
    "shell settings put global stay_on_while_plugged_in 7") exit 0 ;;
    "shell locksettings get-disabled") echo "${FAKE_LOCK:-true}$cr" ;;
    "shell cmd package set-home-activity "*)
        if [ -n "${FAKE_HOME_STAYS:-}" ]; then echo "Error: Failed to set default home.$cr"; exit 1; fi
        : > "$FAKE_HOME_SET"; echo "Success$cr" ;;
    "shell cmd package resolve-activity "*)
        echo "priority=0 preferredOrder=0 match=0x108000 specificIndex=-1 isDefault=true$cr"
        if [ -e "$FAKE_HOME_SET" ]; then echo "com.erplora.app/.HomeScreen$cr"; else echo "com.zui.launcher/.drawer.DrawerLauncher$cr"; fi ;;
    "shell cmd overlay enable-exclusive --category com.android.internal.systemui.navbar.gestural")
        if [ -n "${FAKE_NO_GESTURES:-}" ]; then
            echo "Error: Unable to retrieve overlay information for com.android.internal.systemui.navbar.gestural$cr"; exit 255
        fi
        [ -n "${FAKE_GESTURES_IGNORED:-}" ] || : > "$FAKE_GESTURES_SET" ;;
    "shell settings get secure navigation_mode")
        if [ -e "$FAKE_GESTURES_SET" ]; then echo "2$cr"; else echo "0$cr"; fi ;;
    *) echo "fake adb: unexpected call: $*" >&2; exit 99 ;;
esac
FAKE
chmod +x "$tmp_dir/bin/adb"
# Android takes a moment to report a new navigation mode, and the script waits for it; the tests do not.
printf '#!/usr/bin/env bash\nexit 0\n' > "$tmp_dir/bin/sleep"
chmod +x "$tmp_dir/bin/sleep"

# Runs the script with the fake tablet. Leaves the exit code in $status, stdout+stderr in $out
# and the adb calls, one per line, in $calls.
run() {
    export FAKE_LOG="$tmp_dir/calls" FAKE_HOME_SET="$tmp_dir/home-set" FAKE_GESTURES_SET="$tmp_dir/gestures-set"
    rm -f "$FAKE_LOG" "$FAKE_HOME_SET" "$FAKE_GESTURES_SET"
    : > "$FAKE_LOG"
    out=$(PATH="$tmp_dir/bin:$PATH" bash "$SCRIPT" "$@" 2>&1)
    status=$?
    calls=$(cat "$FAKE_LOG")
}

expect() { # $1 = case, $2 = expected exit code
    if [ "$status" -eq "$2" ]; then ok "$1"; else bad "$1" "exit $status, expected $2 — $out"; fi
}
check() { # $1 = case, $2 = what to show if it fails, then the command that has to succeed
    local name=$1 detail=$2
    shift 2
    if "$@"; then ok "$name"; else bad "$name" "$detail"; fi
}
called()     { grep -qxF -- "$1" <<<"$calls"; }
not_called() { ! grep -qF -- "$1" <<<"$calls"; }
says()       { grep -qiF -- "$1" <<<"$out"; }
not_says()   { ! grep -qiF -- "$1" <<<"$out"; }
no_calls()   { [ -z "$calls" ]; }

HOME_SCREEN=com.erplora.app/com.erplora.app.HomeScreen

echo "prepare-tablet.sh"

run "$APK"
expect "a tablet ready for it is prepared" 0
check "the copy it is given is installed" "$calls" called "install -r $APK"
check "the screen stays on while plugged in" "$calls" called "shell settings put global stay_on_while_plugged_in 7"
check "the screen lock is checked" "$calls" called "shell locksettings get-disabled"
check "it does not try to switch a component on, which a published copy refuses" "$calls" not_called "pm enable"
check "ERPlora becomes the home screen" "$calls" called "shell cmd package set-home-activity $HOME_SCREEN"
check "it says how to go back to the launcher it had before" "$out" \
    says "adb shell cmd package set-home-activity com.zui.launcher/.drawer.DrawerLauncher"
check "the way back does not touch the state of a component" "$out" not_says "default-state"
check "the tablet is switched to gesture navigation" "$calls" \
    called "shell cmd overlay enable-exclusive --category com.android.internal.systemui.navbar.gestural"
check "it checks that gesture navigation took" "$calls" called "shell settings get secure navigation_mode"

FAKE_CR=1 run "$APK"
expect "the \\r of older adb versions does not break the checks" 0

run
expect "without the copy to install it does nothing" 2
check "no call to the tablet without the copy" "$calls" no_calls
run "$tmp_dir/missing.apk"
expect "a copy that is not there is refused" 2

FAKE_STATE="error: no devices/emulators found" FAKE_STATE_EXIT=1 run "$APK"
expect "without a tablet plugged in it stops" 1
check "nothing is installed without a tablet" "$calls" not_called "install"

FAKE_INSTALL="Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE: Existing package com.erplora.app signatures do not match newer version; ignoring!]" \
    FAKE_INSTALL_EXIT=1 run "$APK"
expect "a copy signed with another key already installed stops it" 1
check "it says to uninstall the other copy" "$out" says "uninstall"
check "nothing else changes after a failed install" "$calls" not_called "stay_on_while_plugged_in"

FAKE_INSTALL="Failure [INSTALL_FAILED_VERSION_DOWNGRADE]" run "$APK"
expect "an install that answers Failure with exit 0 still stops it" 1

FAKE_LOCK=false run "$APK"
expect "a tablet with a screen lock stops it" 1
check "it says to set the screen lock to None" "$out" says "None"
check "the home screen is not touched while there is a lock" "$calls" not_called "set-home-activity"
check "the navigation is not touched while there is a lock" "$calls" not_called "overlay"

FAKE_HOME_STAYS=1 run "$APK"
expect "a home screen Android did not take stops it" 1
check "it says what Android answered" "$out" says "Failed to set default home"

FAKE_NO_GESTURES=1 run "$APK"
expect "a tablet without gesture navigation stops it" 1
check "it says the tablet did not take gesture navigation" "$out" says "gesture navigation"
check "it says what Android answered about the navigation" "$out" says "Unable to retrieve overlay information"

FAKE_GESTURES_IGNORED=1 run "$APK"
expect "a navigation mode that never becomes gestures stops it" 1
check "it says the navigation is still not gestures" "$out" says "gesture navigation"

echo
echo "$pass passed, $fail failed"
[ "$fail" -eq 0 ]
