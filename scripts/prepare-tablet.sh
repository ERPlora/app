#!/usr/bin/env bash
# Prepares an Android tablet to hand to a business, over USB: installs the copy of ERPlora signed by
# Google Play that it is given, keeps the screen on while the tablet is plugged in, checks that the
# screen lock is None and makes ERPlora the home screen. Android opens the home screen when the
# tablet starts and again after ERPlora is updated, so the tablet always comes back to the till.
#
# The tablet goes without a Google account (the business adds its own) and with USB debugging on.
# With several devices plugged in, pick one with ANDROID_SERIAL=<serial>.
#
# Usage: scripts/prepare-tablet.sh <erplora.apk>
# Exit:  0 prepared · 1 a step failed, saying what to do · 2 wrong usage
set -uo pipefail

PACKAGE=com.erplora.app
# Disabled as shipped, so a copy installed from the store is never offered as home screen.
HOME_SCREEN=$PACKAGE/$PACKAGE.HomeScreen
HOME_SCREEN_SHORT=$PACKAGE/.HomeScreen

fail() { echo "✗ $*" >&2; exit 1; }

# Older adb versions end every line of `adb shell` with `\r`.
tablet() { adb shell "$@" | tr -d '\r'; }

home_screen() {
    tablet cmd package resolve-activity --brief -a android.intent.action.MAIN \
        -c android.intent.category.HOME | tail -n 1
}

apk=${1:-}
if [ $# -ne 1 ] || [ ! -f "$apk" ]; then
    echo "usage: $0 <erplora.apk>   (the copy signed by Google Play)" >&2
    exit 2
fi

state=$(adb get-state 2>&1) || fail "no tablet ready over USB: $state"

echo "→ Installing $apk"
installed=$(adb install -r "$apk" 2>&1)
if ! grep -q '^Success' <<<"$installed"; then
    if grep -q 'INSTALL_FAILED_UPDATE_INCOMPATIBLE' <<<"$installed"; then
        fail "a copy of ERPlora signed with another key is installed: uninstall it from the tablet and run this again"
    fi
    fail "the install failed: $installed"
fi

echo "→ Screen always on while plugged in"
tablet settings put global stay_on_while_plugged_in 7 || fail "could not keep the screen on"

echo "→ Checking the screen lock"
lock=$(tablet locksettings get-disabled)
[ "$lock" = true ] || fail "the screen lock is not None (Android says: $lock). Set Settings › Security › Screen lock to None and run this again"

echo "→ ERPlora as the home screen"
before=$(home_screen)
enabled=$(tablet pm enable "$HOME_SCREEN")
grep -q 'new state: enabled' <<<"$enabled" \
    || fail "could not switch on the home screen of ERPlora, is this copy older than the one that has it? ($enabled)"
tablet cmd package set-home-activity "$HOME_SCREEN" > /dev/null
now=$(home_screen)
[ "$now" = "$HOME_SCREEN_SHORT" ] || fail "Android still opens $now as the home screen"

if [ "$before" != "$HOME_SCREEN_SHORT" ]; then
    echo "  The home screen was $before; to go back to it:"
    echo "  adb shell cmd package set-home-activity $before && adb shell pm default-state $HOME_SCREEN"
fi
echo "✓ Prepared. Restart it (adb reboot): it has to start in ERPlora. Then sign in, open the"
echo "  business and turn USB debugging off."
