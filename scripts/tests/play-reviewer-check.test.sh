#!/usr/bin/env bash
# ─────────────────────────────────────────────────────────────────────────────
# Behaviour test for `scripts/ci/play-reviewer-check.py` — what `publish-play` runs before every
# upload to decide how the review account is checked.
#
# WHY. erplora.com's sign-in takes no scripted sign-in (bot protection and reCAPTCHA), so the
# preflight's login is refused whatever state the account is in. A person signs in with the review
# account in a normal browser, sees it reach its business and the hub open, and writes that version
# in the repo Variable `PLAY_REVIEWER_CHECKED_VERSION`. The release then trusts that check, and only
# for that version: the next version runs the preflight again until a person checks it.
#
# WHAT IT MUST NOT BECOME, and why each one is worse than no confirmation at all:
#
#   · a skip on a loose match      → `v1.2.3`, ` 1.2.3` or `1.2` are not `1.2.3`: only the exact
#                                    version a person wrote skips the sign-in.
#   · a skip when both are empty   → a broken wiring (no version reaching the step) would turn the
#                                    check off for every release.
#   · a skip that checks nothing   → what needs no sign-in still runs: the hub answers `/readyz`.
#   · a silent skip                → the log says a person checked it, and for which version.
#   · a skip that still signs in   → with the confirmation the fake SaaS sees no login at all.
#
# Hermetic: the preflight's fake SaaS and hub on 127.0.0.1, no network, no real credentials.
# Run:  bash scripts/tests/play-reviewer-check.test.sh   (bash + python3's stdlib)
# ─────────────────────────────────────────────────────────────────────────────
set -uo pipefail

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
script="$repo_root/scripts/ci/play-reviewer-check.py"
stub="$repo_root/scripts/tests/play-reviewer-fake-platform.py"
tmp=$(mktemp -d)
stub_pid=""
cleanup() {
    [ -n "$stub_pid" ] && kill "$stub_pid" 2>/dev/null
    rm -rf "$tmp"
}
trap cleanup EXIT

pass=0
fail=0
ok()  { printf '  \033[32m✓\033[0m %s\n' "$1"; pass=$((pass + 1)); }
bad() { printf '  \033[31m✗\033[0m %s\n     %s\n' "$1" "$2"; fail=$((fail + 1)); }

FAKE_EMAIL='reviewer@example.invalid'
FAKE_PASSWORD='s3cr3t-not-a-real-one-8f2c'
FAKE_SLUG='negocio-de-prueba'
VERSION_OUT='1.2.3'

echo "how publish-play checks the review account (a person's confirmation or the preflight)"

if [ ! -f "$script" ]; then
    bad "scripts/ci/play-reviewer-check.py exists" "publish-play has nothing to decide with"
    printf '\n%d passed, %d failed\n' "$pass" "$fail"
    exit 1
fi
ok "scripts/ci/play-reviewer-check.py exists"

start_stub() { # $1 = readyz answer code for the account's hub
    [ -n "$stub_pid" ] && kill "$stub_pid" 2>/dev/null
    rm -f "$tmp/port" "$tmp/logins" "$tmp/logins".*
    printf '{"hubs": ["%s"], "readyz": {"%s": {"code": %s, "body": {"status": "ok"}}}}' \
        "$FAKE_SLUG" "$FAKE_SLUG" "$1" > "$tmp/scenario.json"
    python3 "$stub" "$tmp/scenario.json" "$tmp/port" "$tmp/logins" "$FAKE_EMAIL" "$FAKE_PASSWORD" &
    stub_pid=$!
    for _ in $(seq 1 100); do
        [ -s "$tmp/port" ] && break
        sleep 0.05
    done
    [ -s "$tmp/port" ] || { printf 'FAIL: the fake server did not start\n' >&2; exit 1; }
    port=$(cat "$tmp/port")
}

# run_check <checked version> <version published> <password> [hub slug] → $out, $rc. The env file
# points at a scratch path, so the real root `.env` never feeds the run.
run_check() {
    out=$(env -u PLAY_REVIEWER_EMAIL -u PLAY_REVIEWER_PASSWORD -u PLAY_REVIEWER_HUB \
        -u PLAY_REVIEWER_CHECKED_VERSION -u VERSION \
        PLAY_REVIEWER_ENV_FILE="$tmp/no.env" \
        PLAY_REVIEWER_SAAS_URL="http://127.0.0.1:$port" \
        PLAY_REVIEWER_HUB_URL="http://127.0.0.1:$port/hub/{slug}" \
        PLAY_REVIEWER_CHECKED_VERSION="$1" VERSION="$2" \
        PLAY_REVIEWER_EMAIL="$FAKE_EMAIL" PLAY_REVIEWER_PASSWORD="$3" PLAY_REVIEWER_HUB="${4-$FAKE_SLUG}" \
        python3 "$script" 2>&1)
    rc=$?
}

signed_in() { [ -s "$tmp/logins" ]; }
said() { [[ "$out" == *"$1"* ]]; }
short() { printf '%s' "$out" | tr '\n' ' ' | cut -c1-240; }

# ── 1. A person checked THIS version: no sign-in, the hub still answers ──────
start_stub 200
run_check "$VERSION_OUT" "$VERSION_OUT" ""
if [ "$rc" -eq 0 ] && said "reviewer account checked by a person for $VERSION_OUT" && ! signed_in; then
    ok "checked for $VERSION_OUT, publishing $VERSION_OUT → green, says so, no sign-in"
else
    bad "checked for $VERSION_OUT, publishing $VERSION_OUT → green, says so, no sign-in" \
        "exit $rc, signed in: $(signed_in && echo yes || echo no): $(short)"
fi

start_stub 503
run_check "$VERSION_OUT" "$VERSION_OUT" ""
if [ "$rc" -ne 0 ] && said "hub_not_ready" && ! signed_in; then
    ok "checked, but the hub's /readyz is not up → red hub_not_ready (what needs no sign-in still runs)"
else
    bad "checked, but the hub's /readyz is not up → red hub_not_ready" "exit $rc: $(short)"
fi

start_stub 200
run_check "$VERSION_OUT" "$VERSION_OUT" "" ""
if [ "$rc" -ne 0 ] && said "missing_credentials" && said "PLAY_REVIEWER_HUB"; then
    ok "checked, without PLAY_REVIEWER_HUB → red missing_credentials naming it"
else
    bad "checked, without PLAY_REVIEWER_HUB → red missing_credentials naming it" "exit $rc: $(short)"
fi

# ── 2. No confirmation for this version: the preflight runs and decides ──────
# The wrong password makes the fake SaaS refuse the login: red only if the preflight really ran.
expect_preflight() { # $1 = case, $2 = checked version, $3 = version published
    start_stub 200
    run_check "$2" "$3" "wrong-password"
    if [ "$rc" -ne 0 ] && said "login_rejected" && signed_in && ! said "checked by a person"; then
        ok "$1 → the preflight runs, and its red is the step's red"
    else
        bad "$1 → the preflight runs, and its red is the step's red" "exit $rc: $(short)"
    fi
}
expect_preflight "no confirmation (empty Variable)" "" "$VERSION_OUT"
expect_preflight "confirmation of another version (1.2.2)" "1.2.2" "$VERSION_OUT"
expect_preflight "confirmation written with a «v» (v$VERSION_OUT)" "v$VERSION_OUT" "$VERSION_OUT"
expect_preflight "confirmation with spaces (\" $VERSION_OUT \")" " $VERSION_OUT " "$VERSION_OUT"
expect_preflight "no version reaches the step (both empty)" "" ""
expect_preflight "a confirmation but no version reaches the step" "$VERSION_OUT" ""

start_stub 200
run_check "1.2.2" "$VERSION_OUT" "wrong-password"
if said "1.2.2" && said "$VERSION_OUT"; then
    ok "a confirmation of another version is named next to the version published"
else
    bad "a confirmation of another version is named next to the version published" "$(short)"
fi

start_stub 200
run_check "" "$VERSION_OUT" "$FAKE_PASSWORD"
if [ "$rc" -eq 0 ] && signed_in; then
    ok "no confirmation and a working account → the preflight's green"
else
    bad "no confirmation and a working account → the preflight's green" "exit $rc: $(short)"
fi
if said "$FAKE_PASSWORD"; then
    bad "the password never appears in the output" "the check printed the credential"
else
    ok "the password never appears in the output"
fi

printf '\n%d passed, %d failed\n' "$pass" "$fail"
[ "$fail" -eq 0 ]
