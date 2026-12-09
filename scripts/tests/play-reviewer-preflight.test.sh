#!/usr/bin/env bash
# ─────────────────────────────────────────────────────────────────────────────
# Behaviour test for `scripts/ci/play-reviewer-preflight.py` — the control that answers, BEFORE
# the app is sent to Google, whether the review account really gets inside a living business.
#
# WHY THE CONTROL EXISTS. The instructions handed to Google promise that signing in with the test
# account shows the app working. If the account reaches the empty «Crea tu negocio gratis» screen,
# or an EMPTY hub («Aquí aparecerán tus apps», zero modules), the reviewer cannot see the app and
# rejects it, and a rejection costs another whole round.
#
# WHICH PLATFORM. `erplora.com` is the SaaS and the hubs live at `https://<slug>.erplora.com`. The
# fake servers below speak THEIR contract, read from their code:
#
#   · sign-in    allauth.headless, browser client: GET `/_allauth/browser/v1/config` hands out the
#                `csrftoken` cookie; POST `/_allauth/browser/v1/auth/login` wants it back as
#                `X-CSRFToken` with a same-origin `Origin`, and answers `meta.is_authenticated` plus
#                the `sessionid` cookie (the SaaS's `config/urls.py`, allauth `headless/internal`).
#   · businesses GET `/api/hubs/businesses` with that session (`hubs.business.list`, the SaaS's
#                `hubs/api.py`): `rows[]` with `slug`, `status`, `can_open`, `open_blocked_reason`.
#   · hub up     GET `<hub>/readyz` → `{"status": "ok"}` (the hub's `base/health.py`).
#   · the jump   GET `<hub>/auth/login` → 302 to the SaaS `/hub-login/?…&state=` with the
#                `hub_login_state` cookie; the SaaS answers a form with a one-time `code`; POST
#                `<hub>/auth/callback` opens the hub's session (the hub's `base/auth_views.py`,
#                the SaaS's `accounts/handoff.py`). The same door the reviewer's «Open» goes through.
#   · modules    GET `<hub>/api/me` with that session → `apps[]` (the hub's `base/queries.py`).
#   · sign-out   POST `<hub>/auth/logout`, Django's CSRF pair and a same-origin `Origin` (the
#                hub's `base/auth_views.py`). The review business is on a plan covering ONE
#                device: while a session is open, the next entry is held at the hub's Access page
#                (`/login?entry=held`) and `/api/me` sees nobody.
#
# WHAT THE CONTROL MUST NOT BECOME, and why each one is worse than having no control at all:
#
#   · skipping when unconfigured  → the check quietly stops happening and the submission goes out
#                                   unproven. Missing configuration is a LOUD red naming the
#                                   variables to set.
#   · a hardcoded slug            → it keeps passing after the `.env` points somewhere else, and a
#                                   stale `PLAY_REVIEWER_HUB` survives while its address answers
#                                   404.
#   · a stub that says yes to all → the fake SaaS CHECKS email + password, the CSRF pair and the
#                                   Origin on the login, and demands the session on the list; the
#                                   fake hub demands the state cookie on the callback and its own
#                                   session on `/api/me`, and refuses any cookie of the SaaS. With a
#                                   stub that accepted anything, «send no password» or «list without
#                                   the session» would survive as mutants.
#   · trusting «the hub exists»   → a hub with zero modules is the shell Google saw: the modules
#                                   the account sees inside are what separates «a hub» from «an app».
#   · trusting «status 200»       → the verdict is the body, not the HTTP code.
#   · creating the account        → in allauth.headless the sign-up is its own door
#                                   (`POST …/auth/signup`); the sign-in (`POST …/auth/login`) never
#                                   creates an account (the SaaS's `accounts/doors.py`). The control
#                                   posts only to the sign-in, whatever `is_open_for_signup` says
#                                   (app#7), and the fake SaaS logs any sign-up it would receive.
#   · hiding the mailed code      → the SaaS asks every password sign-in for the code it mails
#                                   (401, pending `login_by_code`, or `verify_email` for an address
#                                   not yet proven). Google's reviewer cannot read that mailbox, so
#                                   it is its own red, `code_required`, naming what the SaaS lacks.
#   · printing the password       → it is never printed, not even on the failure paths.
#
# Every case is hermetic: fake servers on 127.0.0.1, no network, no real credentials. The real run
# is a person's step before submitting (`GOOGLE-PLAY.md`, step 0) and the `publish-play` job's.
#
# Run:  bash scripts/tests/play-reviewer-preflight.test.sh
# Dependency-free: bash + python3's stdlib.
# ─────────────────────────────────────────────────────────────────────────────
set -uo pipefail

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
script="$repo_root/scripts/ci/play-reviewer-preflight.py"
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

# A password shaped like a real one, so «the output never leaks it» is a real assertion. Fake: it
# only ever reaches the stub on 127.0.0.1.
FAKE_EMAIL='reviewer@example.invalid'
FAKE_PASSWORD='s3cr3t-not-a-real-one-8f2c'
# The account's hub in every scenario, and a slug that is NOT the account's. Both fake on purpose:
# the production slug lives ONLY in the root `.env` (PLAY_REVIEWER_HUB).
FAKE_SLUG='negocio-de-prueba'
GHOST_SLUG='hub-que-no-es-suyo'

echo "the guard before sending the app to Google Play (SaaS + hub)"

if [ ! -f "$script" ]; then
    bad "scripts/ci/play-reviewer-preflight.py exists" \
        "without it the app can be sent to Google with the review account broken and nobody knows until the rejection"
    printf '\n%d passed, %d failed\n' "$pass" "$fail"
    exit 1
fi
ok "scripts/ci/play-reviewer-preflight.py exists"

# ── The fake SaaS + fake hub ─────────────────────────────────────────────────
# One server plays both, routed by path: `/_allauth/…`, `/api/hubs/…` and `/hub-login/` are the
# SaaS; `/hub/<slug>/…` is that hub. Each login POST is logged (with its User-Agent), so «the
# credentials were never sent» and the Cloudflare trap have a test.
cat > "$tmp/stub.py" <<'STUB'
import html, json, sys
from http.cookies import SimpleCookie
from http.server import BaseHTTPRequestHandler, HTTPServer
from urllib.parse import parse_qs, urlencode, urlsplit

scenario = json.load(open(sys.argv[1]))
port_file, login_log = sys.argv[2], sys.argv[3]
expected_email, expected_password = sys.argv[4], sys.argv[5]
CSRF = "csrf-of-the-saas"
HUB_CSRF = "csrf-of-the-hub"
SAAS_SESSION = "saas-session"
HUB_SESSION = "hub-session"
CODE = "one-time-code"
STATE = "state-of-this-browser"
HUBS = scenario.get("hubs", [])
LIVE = scenario.get("readyz", {})
# The hub's sessions still open, across every run against this server: another device's when the
# scenario says so. The test reads how many are left from `<login_log>.hub_sessions`.
OPEN = {f"another-device-{n}" for n in range(scenario.get("open_sessions", 0))}
DEVICES_COVERED = scenario.get("devices_covered", 1)
opened = 0


def count_sessions():
    with open(login_log + ".hub_sessions", "w") as fh:
        fh.write(str(len(OPEN)))


count_sessions()


class H(BaseHTTPRequestHandler):
    def origin(self):
        return f"http://127.0.0.1:{self.server.server_address[1]}"

    def cookies(self):
        jar = SimpleCookie(self.headers.get("Cookie", ""))
        return {name: morsel.value for name, morsel in jar.items()}

    def _send(self, code, body=b"", *, headers=(), content_type="application/json"):
        if isinstance(body, (dict, list)):
            body = json.dumps(body)
        raw = body.encode() if isinstance(body, str) else body
        self.send_response(code)
        self.send_header("content-type", content_type)
        for name, value in headers:
            self.send_header(name, value)
        self.send_header("content-length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def _redirect(self, location, *headers):
        self._send(302, b"", headers=[("Location", location), *headers], content_type="text/html")

    def _hub_path(self, path):
        """`/hub/<slug>/rest` → (`slug`, `/rest`)."""
        slug, _, rest = path[len("/hub/"):].partition("/")
        return slug, "/" + rest

    def _saas_cookie_leaked(self):
        """A browser never sends `erplora.com`'s host-only cookies to `<slug>.erplora.com`; Python's
        cookiejar does, and both sites call their session `sessionid` and their CSRF cookie
        `csrftoken`. Here both live on 127.0.0.1, so the fake hub refuses any cookie of the SaaS
        outright."""
        cookies = self.cookies()
        if cookies.get("csrftoken") == CSRF or cookies.get("sessionid") == SAAS_SESSION:
            self._send(400, {"error": {"code": "saas_cookie_leaked"}})
            return True
        return False

    def do_GET(self):
        url = urlsplit(self.path)
        query = {k: v[0] for k, v in parse_qs(url.query).items()}
        if url.path == "/_allauth/browser/v1/config":
            # allauth's browser views call get_token(): this is where the CSRF cookie comes from.
            return self._send(
                200,
                {"status": 200, "data": {"account": {
                    "login_methods": ["email"],
                    "is_open_for_signup": scenario.get("signup_open", False),
                }}},
                headers=[("Set-Cookie", f"csrftoken={CSRF}; Path=/; SameSite=Lax")],
            )
        if url.path == "/api/hubs/businesses":
            # Session-only door, like ninja's django_auth: without the cookie, the 401 envelope.
            if self.cookies().get("sessionid") != SAAS_SESSION:
                return self._send(401, {"error": {"code": "unauthorized", "message": "Unauthorized"}})
            blocked = scenario.get("blocked", {})
            rows = [
                {
                    "id": str(i), "slug": s, "name": s, "host": f"{s}.erplora.com",
                    "status": "preparing" if s in blocked else "active",
                    "role": "hub_owner",
                    "can_open": s not in blocked,
                    "open_blocked_reason": blocked.get(s),
                }
                for i, s in enumerate(HUBS)
            ]
            return self._send(
                scenario.get("hubs_status", 200),
                {"rows": rows, "total": len(rows), "limit": 100, "offset": 0,
                 "invitations": [], "ownership_offers": []},
            )
        if url.path == "/hub-login/":
            slug = query.get("hub", "")
            if self.cookies().get("sessionid") != SAAS_SESSION:
                return self._redirect(f"/login?{urlencode({'next': self.path})}")
            error = scenario.get("hub_login_error")
            if error or slug not in HUBS:
                return self._redirect(f"/login/error?{urlencode({'code': error or 'not_a_member', 'hub': slug})}")
            action = scenario.get("form_action") or f"{self.origin()}/hub/{slug}/auth/callback"
            fields = {"code": CODE, "next": query.get("next", "/"), "state": query.get("state", "")}
            inputs = "".join(
                f'<input type="hidden" name="{n}" value="{html.escape(v)}">' for n, v in fields.items()
            )
            page = (
                '<!DOCTYPE html><html><body><form id="hub-login-form" method="post" '
                f'action="{html.escape(action)}">{inputs}<p>Opening your business…</p></form>'
                '<script>document.getElementById("hub-login-form").submit();</script></body></html>'
            )
            return self._send(200, page, content_type="text/html; charset=utf-8")
        if url.path.startswith("/hub/"):
            if self._saas_cookie_leaked():
                return
            slug, rest = self._hub_path(url.path)
            spec = LIVE.get(slug)
            if spec is None:
                return self._send(404, {"error": {"code": "not_found"}})
            if rest == "/readyz":
                return self._send(spec.get("code", 200), spec.get("body", {"status": "ok"}))
            if rest == "/auth/login":
                # Like the hub's login_redirect: the state goes in a cookie for the callback only.
                target = f"{self.origin()}/hub-login/?{urlencode({'hub': slug, 'next': query.get('next', '/'), 'state': STATE})}"
                return self._redirect(
                    target, ("Set-Cookie", f"hub_login_state={STATE}; Path=/hub/{slug}/auth/callback; HttpOnly")
                )
            if rest == "/api/me":
                signed_in = self.cookies().get("sessionid") in OPEN and not scenario.get("me_anonymous")
                if not signed_in:
                    return self._send(200, {"user": None, "scope": {"kind": "host", "key": slug},
                                            "permissions": [], "menu": [], "apps": []})
                body = {"user": {"id": "1", "label": "Reviewer"}, "scope": {"kind": "host", "key": slug},
                        "menu": [], "language": "es"}
                if not scenario.get("me_without_apps"):
                    body["apps"] = [{"label": a, "state": "on"} for a in scenario.get("apps", ["sales", "inventory"])]
                return self._send(200, body)
        self._send(404, {"detail": "nope"})

    def do_POST(self):
        url = urlsplit(self.path)
        raw = self.rfile.read(int(self.headers.get("content-length", 0) or 0))
        if url.path == "/_allauth/browser/v1/auth/signup":
            # The control must never knock on this door: it is the one that creates accounts.
            with open(login_log + ".signups", "a") as fh:
                fh.write(self.headers.get("User-Agent", "") + "\n")
            return self._send(400, {"status": 400, "errors": [{"code": "not_expected_here"}]})
        if url.path == "/_allauth/browser/v1/auth/login":
            with open(login_log, "a") as fh:
                fh.write(self.headers.get("User-Agent", "") + "\n")
            # Django's CsrfViewMiddleware: the cookie and the header must match, and an unsafe
            # request carries a same-origin Origin.
            cookie = self.cookies().get("csrftoken")
            if not cookie or cookie != self.headers.get("X-CSRFToken") or self.headers.get("Origin") != self.origin():
                return self._send(403, "<h1>Forbidden (CSRF)</h1>", content_type="text/html")
            try:
                sent = json.loads(raw or b"{}")
            except ValueError:
                sent = {}
            if sent.get("email") != expected_email or sent.get("password") != expected_password:
                return self._send(400, {"status": 400, "errors": [{
                    "message": "The email address and/or password you specified are not correct.",
                    "code": "email_password_mismatch", "param": "password"}]})
            # A pending step (second factor, mailed code) only ever follows the RIGHT password.
            if "login" in scenario:
                return self._send(scenario["login"]["code"], scenario["login"]["body"])
            if scenario.get("login_unauthenticated"):
                return self._send(200, {"status": 200, "data": {}, "meta": {"is_authenticated": False}})
            return self._send(
                200,
                {"status": 200, "data": {"user": {"email": expected_email}}, "meta": {"is_authenticated": True}},
                headers=[("Set-Cookie", f"sessionid={SAAS_SESSION}; Path=/; HttpOnly; SameSite=Lax")],
            )
        if url.path.startswith("/hub/"):
            if self._saas_cookie_leaked():
                return
            slug, rest = self._hub_path(url.path)
            if rest == "/auth/callback" and slug in LIVE:
                form = {k: v[0] for k, v in parse_qs(raw.decode()).items()}
                # The hub redeems a code only with THIS browser's state, and only a good code.
                if self.cookies().get("hub_login_state") != form.get("state") or form.get("code") != CODE:
                    return self._send(403, "<p>Sign in again</p>", content_type="text/html")
                error = scenario.get("callback_error")
                if error:
                    return self._redirect(f"{self.origin()}/hub-login/?{urlencode({'hub': slug, 'error': error})}")
                global opened
                opened += 1
                if len(OPEN) >= DEVICES_COVERED:
                    # Entering would sign the other device out: the hub holds the entry in a
                    # session of its own and asks at its Access page. Nobody is signed in.
                    return self._redirect(
                        f"/hub/{slug}/login?{urlencode({'entry': 'held', 'next': form.get('next', '/')})}",
                        ("Set-Cookie", f"sessionid=held-entry-{opened}; Path=/; HttpOnly; SameSite=Lax"),
                    )
                session = f"{HUB_SESSION}-{opened}"
                OPEN.add(session)
                count_sessions()
                # `next` is a path of the hub (the hub's safe_next): here, under its prefix. Django's
                # login rotates the CSRF token, so the hub's `csrftoken` comes with the session.
                return self._redirect(
                    f"/hub/{slug}{form.get('next', '/')}",
                    ("Set-Cookie", f"sessionid={session}; Path=/; HttpOnly; SameSite=Lax"),
                    ("Set-Cookie", f"csrftoken={HUB_CSRF}; Path=/; SameSite=Lax"),
                )
            if rest == "/auth/logout" and slug in LIVE:
                # Django's CsrfViewMiddleware, as on the SaaS's login: cookie, header and Origin.
                cookie = self.cookies().get("csrftoken")
                if not cookie or cookie != self.headers.get("X-CSRFToken") or self.headers.get("Origin") != self.origin():
                    return self._send(403, "<h1>Forbidden (CSRF)</h1>", content_type="text/html")
                if scenario.get("logout_status"):
                    return self._send(scenario["logout_status"], "<h1>Server Error</h1>", content_type="text/html")
                OPEN.discard(self.cookies().get("sessionid"))
                count_sessions()
                return self._redirect(f"{self.origin()}/logout")
        self._send(404, {"detail": "nope"})

    def log_message(self, *a):
        pass


srv = HTTPServer(("127.0.0.1", 0), H)
with open(port_file, "w") as fh:
    fh.write(str(srv.server_address[1]))
srv.serve_forever()
STUB

start_stub() { # $1 = scenario json
    [ -n "$stub_pid" ] && kill "$stub_pid" 2>/dev/null
    stub_pid=""
    rm -f "$tmp/port" "$tmp/logins" "$tmp/logins.signups" "$tmp/logins.hub_sessions"
    printf '%s' "$1" > "$tmp/scenario.json"
    python3 "$tmp/stub.py" "$tmp/scenario.json" "$tmp/port" "$tmp/logins" "$FAKE_EMAIL" "$FAKE_PASSWORD" &
    stub_pid=$!
    for _ in $(seq 1 100); do
        [ -s "$tmp/port" ] && break
        sleep 0.05
    done
    if [ ! -s "$tmp/port" ]; then
        printf 'FAIL: the fake server did not start\n' >&2
        exit 1
    fi
    port=$(cat "$tmp/port")
}

# A hub that is exactly what a reviewer must find: in the account, open, up, with modules.
healthy() { # $1 = extra scenario keys (with a trailing comma) or ""
    printf '{%s"hubs": ["%s"], "readyz": {"%s": {"code": 200, "body": {"status": "ok"}}}}' "${1:-}" "$FAKE_SLUG" "$FAKE_SLUG"
}

# run_preflight <env-file> [hub-url-template] [saas-url] → stdout+stderr in $out, exit code in $rc.
# The env file is what the control reads when the variables are not exported: a scratch file keeps
# the real root `.env` (and the real credentials) out of the test.
run_preflight() {
    out=$(env -u PLAY_REVIEWER_EMAIL -u PLAY_REVIEWER_PASSWORD -u PLAY_REVIEWER_HUB \
        PLAY_REVIEWER_ENV_FILE="$1" \
        PLAY_REVIEWER_SAAS_URL="${3:-http://127.0.0.1:$port}" \
        PLAY_REVIEWER_HUB_URL="${2:-http://127.0.0.1:$port/hub/{slug\}}" \
        python3 "$script" 2>&1)
    rc=$?
}

write_env() { # $1=file, $2=slug  (the credentials live only in this scratch file)
    cat > "$1" <<EOF
PLAY_REVIEWER_EMAIL=$FAKE_EMAIL
PLAY_REVIEWER_PASSWORD=$FAKE_PASSWORD
PLAY_REVIEWER_HUB=$2
EOF
}

no_password_in_output() { # $1 = case name
    if [[ "$out" == *"$FAKE_PASSWORD"* ]]; then
        bad "$1 — the password does NOT appear in the output" \
            "the control printed the credential: it would end up in a log, a PR or the scrollback"
    fi
}

# expect_fail <case> <env-file> <expected code> [hub-url-template] [saas-url]
expect_fail() {
    local name=$1 envfile=$2 want=$3 hub_url=${4:-} saas_url=${5:-}
    run_preflight "$envfile" "$hub_url" "$saas_url"
    if [ "$rc" -eq 0 ]; then
        bad "$name" "the control came out GREEN (exit 0): it would let the app go to Google with this broken"
    elif [[ "$out" != *"$want"* ]]; then
        bad "$name" "it fails, but not with \`$want\`: $(printf '%s' "$out" | tr '\n' ' ' | cut -c1-240)"
    else
        ok "$name"
    fi
    no_password_in_output "$name"
}

# expect_said <case> <text>: the last red names what happened (a red that does not is «fixed» by
# deleting the check that caught it, or approved by the next check by accident — mutants did both).
expect_said() {
    if [[ "$out" == *"$2"* ]]; then
        ok "$1"
    else
        bad "$1" "the message does not say \`$2\`: $(printf '%s' "$out" | tr '\n' ' ' | cut -c1-240)"
    fi
}

# ── 1. The good case: the account signs in and lands inside a living business ─
# Also the proof that the control SENDS what it claims: the fake SaaS refuses the login without
# the exact email + password, the CSRF pair and the Origin; the list without the session; the fake
# hub refuses the callback without this browser's state, and `/api/me` without the hub's session.
start_stub "$(healthy)"
write_env "$tmp/env.ok" "$FAKE_SLUG"
run_preflight "$tmp/env.ok"
if [ "$rc" -eq 0 ]; then
    ok "account with its open hub, /readyz ok and 2 modules inside → GREEN"
else
    bad "account with its open hub, /readyz ok and 2 modules inside → GREEN" \
        "the control went red on the good case (exit $rc): $(printf '%s' "$out" | tr '\n' ' ' | cut -c1-240)"
fi
expect_said "the green names the modules the reviewer will see" "inventory"
if [[ "$out" == *"$FAKE_PASSWORD"* ]]; then
    bad "the good case does not print the password" "the control printed the credential"
else
    ok "the good case does not print the password"
fi

# 🪤 With urllib's default User-Agent, Cloudflare answers 403 «error code: 1010» and the control
# dies at the login. It sends its own.
ua=$(head -n1 "$tmp/logins" 2>/dev/null)
if [ -z "$ua" ]; then
    bad "the login sends its own User-Agent" "the fake server saw no login request"
elif [[ "$ua" == Python-urllib* ]]; then
    bad "the login sends its own User-Agent" "it sends \`$ua\`: a WAF cuts it and the control never reaches the hub"
else
    ok "the login sends its own User-Agent (a WAF cuts urllib's)"
fi

# ── 2. THE TEST OF THE TEST: the control must CATCH THE POSITIVE ─────────────
# Every case below is a real failure Google would see, and the control must come out RED.

# 2a. A slug that is not the account's: a `.env` pointing at a dead hub.
start_stub "$(healthy)"
write_env "$tmp/env.ghost" "$GHOST_SLUG"
expect_fail "🔴 a slug that is not the account's → RED" "$tmp/env.ghost" "hub_not_in_account"
expect_said "…and it names the slug that IS the account's" "$FAKE_SLUG"

# 2b. The business exists but the SaaS will not open it (being prepared, suspended, deleting).
start_stub "$(healthy "\"blocked\": {\"$FAKE_SLUG\": \"preparing\"},")"
write_env "$tmp/env.blocked" "$FAKE_SLUG"
expect_fail "🔴 the SaaS cannot open the business (still preparing) → RED" "$tmp/env.blocked" "hub_not_ready"
expect_said "…and it says why (\`preparing\`)" "preparing"

# 2c. The hub service is down — a 502 from the runtime.
start_stub "{\"hubs\": [\"$FAKE_SLUG\"], \"readyz\": {\"$FAKE_SLUG\": {\"code\": 502, \"body\": {}}}}"
write_env "$tmp/env.down" "$FAKE_SLUG"
expect_fail "🔴 the hub answers 502 → RED" "$tmp/env.down" "hub_not_ready"
expect_said "…and the red says 502 (not approved by the next check by accident)" "502"

# 2d. Nothing answers for that hub at that address.
start_stub "{\"hubs\": [\"$FAKE_SLUG\"], \"readyz\": {}}"
write_env "$tmp/env.404" "$FAKE_SLUG"
expect_fail "🔴 the hub's address answers 404 → RED" "$tmp/env.404" "hub_not_ready"

# 2e. The dead address: nobody listening, the real shape of a dead hub.
start_stub "$(healthy)"
write_env "$tmp/env.dead" "$FAKE_SLUG"
expect_fail "🔴 the hub's address does not answer (nobody listening) → RED" \
    "$tmp/env.dead" "hub_unreachable" 'http://127.0.0.1:1/{slug}'

# 2f. 200, but the runtime declares itself unavailable. The HTTP code is not the verdict.
start_stub "{\"hubs\": [\"$FAKE_SLUG\"], \"readyz\": {\"$FAKE_SLUG\": {\"code\": 200, \"body\": {\"status\": \"unavailable\", \"reason\": \"migrations\"}}}}"
write_env "$tmp/env.degraded" "$FAKE_SLUG"
expect_fail "🔴 200 but \`status: unavailable\` → RED (the 200 is not the verdict)" "$tmp/env.degraded" "hub_not_ready"

# 2g. 🔴 The hub is alive and EMPTY: «Aquí aparecerán tus apps».
start_stub "$(healthy '"apps": [],')"
write_env "$tmp/env.empty" "$FAKE_SLUG"
expect_fail "🔴 hub alive with ZERO modules inside → RED (the empty shell a reviewer would see)" \
    "$tmp/env.empty" "hub_without_modules"

# 2h. The account has no business at all — where the issue started.
start_stub '{"hubs": [], "readyz": {}}'
write_env "$tmp/env.nohubs" "$FAKE_SLUG"
expect_fail "🔴 the account has no hub → RED (the signup screen the reviewer saw)" \
    "$tmp/env.nohubs" "no_hubs"

# 2i. The credentials stopped working: allauth answers 400 `email_password_mismatch`.
start_stub '{"hubs": [], "readyz": {}}'
cat > "$tmp/env.badcreds" <<EOF
PLAY_REVIEWER_EMAIL=$FAKE_EMAIL
PLAY_REVIEWER_PASSWORD=not-the-password-anymore
PLAY_REVIEWER_HUB=$FAKE_SLUG
EOF
expect_fail "🔴 the SaaS rejects the login → RED" "$tmp/env.badcreds" "login_rejected"
expect_said "…and the red says 400" "400"
expect_said "…and names allauth's reason" "email_password_mismatch"

# 2j. The login waits for a step the reviewer cannot take (a second factor): 401 with a flow.
start_stub "$(healthy '"login": {"code": 401, "body": {"status": 401, "data": {"flows": [{"id": "mfa_authenticate", "is_pending": true}]}, "meta": {"is_authenticated": false}}},')"
write_env "$tmp/env.mfa" "$FAKE_SLUG"
expect_fail "🔴 the login asks for a second factor → RED" "$tmp/env.mfa" "login_rejected"
expect_said "…and names the pending step" "mfa_authenticate"

# 2k. 200 to the login, but no authenticated session: nothing to go on with.
start_stub "$(healthy '"login_unauthenticated": true,')"
write_env "$tmp/env.noauth" "$FAKE_SLUG"
expect_fail "🔴 login 200 without \`is_authenticated\` → RED" "$tmp/env.noauth" "login_rejected"

# 2l. The SaaS does not answer at all. Without this case «SaaS down = green» would survive.
start_stub "$(healthy)"
write_env "$tmp/env.saasdown" "$FAKE_SLUG"
expect_fail "🔴 the SaaS does not answer (nobody listening) → RED" "$tmp/env.saasdown" "saas_unreachable" "" "http://127.0.0.1:1"

# 2m. The SaaS will not list the account's businesses.
start_stub "$(healthy '"hubs_status": 500,')"
write_env "$tmp/env.nolist" "$FAKE_SLUG"
expect_fail "🔴 the SaaS answers 500 to the list of businesses → RED" "$tmp/env.nolist" "hubs_unreadable"

# 2n. Signup open is NOT a reason to stop (app#7). The sign-in never creates an account — the
# sign-up is allauth.headless's other door — so the control signs in as the reviewer does, and it
# proves the account instead of refusing to look (`signup_open` sent nobody's credentials, so it
# could never tell a working account from a missing one: run 40557564120, 27/10).
start_stub "$(healthy '"signup_open": true,')"
write_env "$tmp/env.signup" "$FAKE_SLUG"
run_preflight "$tmp/env.signup"
if [ "$rc" -eq 0 ]; then
    ok "signup open at the SaaS → still signs in and goes on → GREEN"
else
    bad "signup open at the SaaS → still signs in and goes on → GREEN" \
        "the control stopped (exit $rc): $(printf '%s' "$out" | tr '\n' ' ' | cut -c1-240)"
fi
no_password_in_output "signup open"
if [ -s "$tmp/logins" ]; then
    ok "…the credentials were sent to the sign-in"
else
    bad "…the credentials were sent to the sign-in" "no login POST reached the SaaS"
fi
if [ -s "$tmp/logins.signups" ]; then
    bad "…and nothing was posted to the sign-up" "the control knocked on \`auth/signup\`, the door that creates accounts"
else
    ok "…and nothing was posted to the sign-up (the door that creates accounts)"
fi

# 2n'. The account exists, but erplora.com asks for the code it mails at every password sign-in:
# 401 with the pending flow `login_by_code` (the SaaS's `accounts/tests/test_sign_in_code.py`).
# Google's reviewer cannot read that mailbox: its own red, naming what the SaaS lacks.
start_stub "$(healthy '"login": {"code": 401, "body": {"status": 401, "data": {"flows": [{"id": "login"}, {"id": "login_by_code", "is_pending": true}]}, "meta": {"is_authenticated": false}}},')"
write_env "$tmp/env.code" "$FAKE_SLUG"
expect_fail "🔴 the SaaS asks the account for the mailed sign-in code → RED \`code_required\`" "$tmp/env.code" "code_required"
expect_said "…naming the pending step" "login_by_code"
expect_said "…and what the SaaS has to do about it" "as a review account in the SaaS"

# An address not yet proven gets the same mailed code, as `verify_email`.
start_stub "$(healthy '"login": {"code": 401, "body": {"status": 401, "data": {"flows": [{"id": "verify_email", "is_pending": true}]}, "meta": {"is_authenticated": false}}},')"
write_env "$tmp/env.verify" "$FAKE_SLUG"
expect_fail "🔴 the SaaS asks the account to verify its email by code → RED \`code_required\`" "$tmp/env.verify" "code_required"
expect_said "…naming the pending step" "verify_email"

# A 401 with no pending flow is not the code: it stays `login_rejected`.
start_stub "$(healthy '"login": {"code": 401, "body": {"status": 401, "data": {"flows": [{"id": "login"}]}, "meta": {"is_authenticated": false}}},')"
write_env "$tmp/env.401" "$FAKE_SLUG"
expect_fail "🔴 a 401 with no pending flow → RED \`login_rejected\` (not the code)" "$tmp/env.401" "login_rejected"

# 2o. The SaaS refuses the jump into the hub (the account is no member of it any more).
start_stub "$(healthy '"hub_login_error": "not_a_member",')"
write_env "$tmp/env.notmember" "$FAKE_SLUG"
expect_fail "🔴 the SaaS refuses the jump into the hub → RED" "$tmp/env.notmember" "hub_session_refused"
expect_said "…and names the SaaS's reason" "not_a_member"

# 2p. The hub refuses the code (it could not redeem it at the SaaS).
start_stub "$(healthy '"callback_error": "invalid_code",')"
write_env "$tmp/env.badcode" "$FAKE_SLUG"
expect_fail "🔴 the hub refuses the one-time code → RED" "$tmp/env.badcode" "hub_session_refused"
expect_said "…and names the hub's reason" "invalid_code"

# 2q. The SaaS's form would post the one-time code somewhere that is not the hub: never sent.
start_stub "$(healthy '"form_action": "http://127.0.0.1:1/elsewhere",')"
write_env "$tmp/env.elsewhere" "$FAKE_SLUG"
expect_fail "🔴 the jump's form points outside the hub → RED, the code is not posted" \
    "$tmp/env.elsewhere" "hub_session_refused"

# 2r. The jump ends but the hub does not know the session: it cannot say what the reviewer sees.
start_stub "$(healthy '"me_anonymous": true,')"
write_env "$tmp/env.anon" "$FAKE_SLUG"
expect_fail "🔴 after the jump the hub still sees nobody → RED" "$tmp/env.anon" "hub_session_refused"

# 2s. The hub answers `/api/me` without the list of apps: nothing to count → RED with its own code.
start_stub "$(healthy '"me_without_apps": true,')"
write_env "$tmp/env.noapps" "$FAKE_SLUG"
expect_fail "🔴 \`/api/me\` without \`apps\` → RED (cannot check what the reviewer sees)" \
    "$tmp/env.noapps" "hub_detail_withheld"

# ── 2b. It leaves the business free for the next entry ──────────────────────
# The review business covers one device. A session the control leaves open holds the next entry
# with the account at the hub's Access page: the next release's run went red `hub_session_refused`,
# and Google's reviewer would have met the «sign the other device out?» question.
open_sessions() { cat "$tmp/logins.hub_sessions" 2>/dev/null || echo "?"; }

expect_no_session_left() { # $1 = case name
    if [ "$(open_sessions)" = "0" ]; then
        ok "$1"
    else
        bad "$1" "$(open_sessions) session(s) of the hub are still open: the next entry with the account is held"
    fi
}

start_stub "$(healthy)"
write_env "$tmp/env.twice" "$FAKE_SLUG"
for pass_number in 1 2; do
    run_preflight "$tmp/env.twice"
    if [ "$rc" -eq 0 ]; then
        ok "run $pass_number in a row against the same one-device business → GREEN"
    else
        bad "run $pass_number in a row against the same one-device business → GREEN" \
            "exit $rc: $(printf '%s' "$out" | tr '\n' ' ' | cut -c1-240)"
    fi
done
expect_no_session_left "…and it signs out of the hub after each run"

start_stub "$(healthy '"apps": [],')"
write_env "$tmp/env.redtwice" "$FAKE_SLUG"
expect_fail "🔴 a red run (zero modules) …" "$tmp/env.redtwice" "hub_without_modules"
expect_no_session_left "…signs out of the hub as well"
expect_fail "…so the next run meets the same red, not a held entry" "$tmp/env.redtwice" "hub_without_modules"

start_stub "$(healthy '"logout_status": 500,')"
write_env "$tmp/env.logout500" "$FAKE_SLUG"
expect_fail "🔴 the hub does not close the session → RED, everything else being fine" \
    "$tmp/env.logout500" "hub_session_left_open"
expect_said "…and the red says 500" "500"

start_stub "$(healthy '"open_sessions": 1,')"
write_env "$tmp/env.held" "$FAKE_SLUG"
expect_fail "🔴 another device holds the business's only session → RED" "$tmp/env.held" "hub_session_refused"
if [[ "$out" == *hub_session_left_open* ]]; then
    bad "…with no second red about a session it never opened" "$(printf '%s' "$out" | tr '\n' ' ' | cut -c1-240)"
else
    ok "…with no second red about a session it never opened"
fi
if [ "$(open_sessions)" = "1" ]; then
    ok "…and the other device keeps its session"
else
    bad "…and the other device keeps its session" "$(open_sessions) session(s) open instead of 1"
fi

# ── 3. No escape valve: missing configuration is RED, never a silent skip ───
start_stub "$(healthy)"
: > "$tmp/env.empty-file"
expect_fail "🔴 no credentials → RED, not a green skip" "$tmp/env.empty-file" "missing_credentials"
missing_out=$out
for var in PLAY_REVIEWER_EMAIL PLAY_REVIEWER_PASSWORD PLAY_REVIEWER_HUB; do
    if [[ "$missing_out" == *"$var"* ]]; then
        ok "the configuration red names \`$var\`"
    else
        bad "the configuration red names \`$var\`" \
            "without the variable's name nobody knows what to set, and the control gets skipped"
    fi
done

cat > "$tmp/env.half" <<EOF
PLAY_REVIEWER_EMAIL=reviewer@example.invalid
PLAY_REVIEWER_PASSWORD=$FAKE_PASSWORD
EOF
expect_fail "🔴 only PLAY_REVIEWER_HUB missing → RED" "$tmp/env.half" "missing_credentials"

# ── 4. The slug comes from the `.env`, the hosts are the new platform's ─────
# A hardcoded slug or tenant host (`<slug>.erplora.com`, the old `<slug>.a.erplora.com`) would keep
# passing with the `.env` pointing elsewhere. The template `{slug}.erplora.com` does not match:
# no label in front of it.
if grep -qE "$FAKE_SLUG|[a-z0-9]([a-z0-9-]*[a-z0-9])?\.erplora\.com" "$script"; then
    bad "no slug is written in the code" \
        "a slug or a tenant host appears in the control: with the \`.env\` pointing at another hub it would stay green"
else
    ok "no slug is written in the code (it comes from PLAY_REVIEWER_HUB)"
fi

# The hubs live at `https://<slug>.erplora.com`; the old `<slug>.a.erplora.com` hosts have no
# DNS. The default must be the address the reviewer's app opens.
if grep -qF '"https://{slug}.erplora.com"' "$script" && ! grep -qF '.a.erplora.com' "$script"; then
    ok "the default hub address is https://{slug}.erplora.com, not the old .a.erplora.com"
else
    bad "the default hub address is https://{slug}.erplora.com" \
        "the control still points at the old .a.erplora.com hosts, which have no DNS"
fi

# ── 5. It runs on the runner's Python, not only on the newest one ───────────
# `publish-play` and the `scripts` job run the system python3 of `ubuntu-latest` (3.12). A local
# formatter targeting 3.14 rewrites `except (A, B):` into PEP 758's `except A, B:`, a
# SyntaxError before 3.14 that would turn every release red without checking anything. The same
# goes for the module the control imports to sign out of the hub.
control_files=("$script" "$repo_root/scripts/ci/hub_logout.py")
if grep -nE '^[[:space:]]*except[[:space:]]+[^(:][^:]*,[^:]*:' "${control_files[@]}"; then
    bad "every multi-type \`except\` is parenthesized (Python < 3.14 parses it)" \
        "an unparenthesized \`except A, B:\` is 3.14-only: the runner's python3 would not even start the control"
else
    ok "every multi-type \`except\` is parenthesized (Python < 3.14 parses it)"
fi

# ── 5b. …and on the python3 a Mac ships (Apple's 3.9) ────────────────────────
# `GOOGLE-PLAY.md` step 0 is `python3 scripts/ci/play-reviewer-preflight.py` on a person's Mac, whose
# python3 is 3.9. There `def cookie(self, name: str) -> str | None:` is evaluated when the class is
# defined, and the control died with a TypeError before checking anything (app#12); the runner's
# 3.12 never sees it. So the 3.9 floor is checked by parsing, whatever python3 runs this test:
#   · the grammar is 3.9's (no `match`, no `except*`…);
#   · an `X | Y` annotation needs `from __future__ import annotations` (never evaluated then);
#   · an `X | Y` type union outside an annotation (`isinstance(v, str | None)`) is 3.10-only.
cat > "$tmp/floor.py" <<'PY'
import ast
import sys

FLOOR = (3, 9)
TYPE_NAMES = {"bool", "bytes", "dict", "float", "frozenset", "int", "list", "set", "str", "tuple", "type"}

with open(sys.argv[1], encoding="utf-8") as fh:
    source = fh.read()
try:
    tree = ast.parse(source, feature_version=FLOOR)
except SyntaxError as exc:
    print(f"line {exc.lineno}: not Python {FLOOR[0]}.{FLOOR[1]} grammar: {exc.msg}")
    sys.exit(0)

deferred = any(
    isinstance(node, ast.ImportFrom)
    and node.module == "__future__"
    and any(alias.name == "annotations" for alias in node.names)
    for node in tree.body
)


def annotations_of(node):
    if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
        args = node.args
        every = args.posonlyargs + args.args + args.kwonlyargs + [args.vararg, args.kwarg]
        return [a.annotation for a in every if a is not None and a.annotation is not None] + (
            [node.returns] if node.returns is not None else []
        )
    if isinstance(node, ast.AnnAssign):
        return [node.annotation]
    return []


def is_type_operand(node):
    return (isinstance(node, ast.Constant) and node.value is None) or (
        isinstance(node, ast.Name) and node.id in TYPE_NAMES
    ) or (isinstance(node, ast.Subscript) and isinstance(node.value, ast.Name) and node.value.id in TYPE_NAMES)


in_annotation = set()
for node in ast.walk(tree):
    for annotation in annotations_of(node):
        for inner in ast.walk(annotation):
            in_annotation.add(id(inner))
            if not deferred and isinstance(inner, ast.BinOp) and isinstance(inner.op, ast.BitOr):
                print(f"line {inner.lineno}: `X | Y` annotation evaluated at definition without `from __future__ import annotations`")

for node in ast.walk(tree):
    if (
        id(node) not in in_annotation
        and isinstance(node, ast.BinOp)
        and isinstance(node.op, ast.BitOr)
        and (is_type_operand(node.left) or is_type_operand(node.right))
    ):
        print(f"line {node.lineno}: `X | Y` type union outside an annotation is Python 3.10+")
PY
floor_problems=""
floor_rc=0
for file in "${control_files[@]}"; do
    problems=$(python3 "$tmp/floor.py" "$file") || floor_rc=$?
    [ -n "$problems" ] && floor_problems+="${file##*/}: $problems "
done
if [ "$floor_rc" -eq 0 ] && [ -z "$floor_problems" ]; then
    ok "the control starts on Python 3.9 (the python3 a Mac ships), not only on the runner's 3.12"
else
    bad "the control starts on Python 3.9 (the python3 a Mac ships), not only on the runner's 3.12" \
        "$(printf '%s' "$floor_problems" | tr '\n' ' ' | cut -c1-400) (exit $floor_rc)"
fi

# ── 6. The `.env` is read the way dotenv reads it ────────────────────────────
# The real root `.env` annotates its lines: `PLAY_REVIEWER_HUB=<slug>   # [var]`. Read raw, the
# comment becomes part of the value: run locally, the control looks for the hub `<slug>   # [var]`
# and signs in as `<email>   # [var]` (CI never sees it, the values come exported).
# A `#` glued to the value, or inside quotes, is data: a password may contain one.
start_stub "$(healthy)"
{
    printf '# Google Play review account\n'
    printf 'PLAY_REVIEWER_EMAIL=%s   # [var]\n' "$FAKE_EMAIL"
    printf 'PLAY_REVIEWER_PASSWORD=%s\t# [secret]\n' "$FAKE_PASSWORD"
    printf 'PLAY_REVIEWER_HUB=%s   # [var]\n' "$FAKE_SLUG"
} > "$tmp/env.comments"
run_preflight "$tmp/env.comments"
if [ "$rc" -eq 0 ]; then
    ok "end-of-line comments in the \`.env\` are not part of the values → GREEN"
else
    bad "end-of-line comments in the \`.env\` are not part of the values → GREEN" \
        "the comment travelled with the value (exit $rc): $(printf '%s' "$out" | tr '\n' ' ' | cut -c1-240)"
fi
no_password_in_output "end-of-line comments"

# check_password_kept <case> <password> <how the .env line writes it>: the fake SaaS only lets in
# this exact password, so a reader that cut it at the `#` comes out red.
check_password_kept() {
    local name=$1 saved=$FAKE_PASSWORD
    FAKE_PASSWORD=$2
    start_stub "$(healthy)"
    {
        printf 'PLAY_REVIEWER_EMAIL=%s\n' "$FAKE_EMAIL"
        printf 'PLAY_REVIEWER_PASSWORD=%s\n' "$3"
        printf 'PLAY_REVIEWER_HUB=%s\n' "$FAKE_SLUG"
    } > "$tmp/env.password"
    run_preflight "$tmp/env.password"
    if [ "$rc" -eq 0 ]; then
        ok "$name"
    else
        bad "$name" "the password reached the SaaS cut or changed (exit $rc): $(printf '%s' "$out" | tr '\n' ' ' | cut -c1-240)"
    fi
    no_password_in_output "$name"
    FAKE_PASSWORD=$saved
}
check_password_kept "a \`#\` glued to the value is part of it (p#ss) → GREEN" \
    's3cr3t#not-a-real-one-8f2c' 's3cr3t#not-a-real-one-8f2c   # [secret]'
check_password_kept "a \` # \` inside double quotes is part of the value → GREEN" \
    's3cr3t # not-a-real-one-8f2c' '"s3cr3t # not-a-real-one-8f2c"   # [secret]'
check_password_kept "a \` # \` inside single quotes is part of the value → GREEN" \
    's3cr3t # not-a-real-one-8f2c' "'s3cr3t # not-a-real-one-8f2c'"

# An empty value that only carries its note is still missing: read raw it became the slug `# set me`
# and the red blamed the account (`hub_not_in_account`) instead of naming the variable to set.
start_stub "$(healthy)"
{
    printf 'PLAY_REVIEWER_EMAIL=%s\n' "$FAKE_EMAIL"
    printf 'PLAY_REVIEWER_PASSWORD=%s\n' "$FAKE_PASSWORD"
    printf 'PLAY_REVIEWER_HUB=   # set me\n'
} > "$tmp/env.empty-commented"
expect_fail "🔴 an empty PLAY_REVIEWER_HUB with only a comment → missing, RED" \
    "$tmp/env.empty-commented" "missing_credentials"

printf '\n'
if [ "$fail" -gt 0 ]; then
    printf 'FAIL: %d case(s) (%d ok)\n' "$fail" "$pass"
    exit 1
fi
printf 'OK: %d case(s)\n' "$pass"
