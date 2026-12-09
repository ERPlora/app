"""The fake SaaS and fake hub that `play-reviewer-preflight.test.sh` runs the Play reviewer preflight against.

One server plays both, routed by path: `/_allauth/…`, `/api/hubs/…` and `/hub-login/` are the SaaS; `/hub/<slug>/…` is
that hub. Each login POST is logged (with its User-Agent), so «the credentials were never sent» and the Cloudflare trap
have a test.

Usage: play-reviewer-fake-platform.py <scenario.json> <port file> <login log> <email> <password>
"""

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
# The entries held at the Access page, by the session that holds each one: where it was going.
HELD = {}
# How the hub's «Devices» names the device signed out by an entry anyway.
OTHER_DEVICE = "Chrome · Android"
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

    def _csrf_refused(self):
        """Django's CsrfViewMiddleware on an unsafe request: the `csrftoken` cookie, the same value as
        `X-CSRFToken`, and a same-origin `Origin`."""
        cookie = self.cookies().get("csrftoken")
        if not cookie or cookie != self.headers.get("X-CSRFToken") or self.headers.get("Origin") != self.origin():
            self._send(403, "<h1>Forbidden (CSRF)</h1>", content_type="text/html")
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
            if rest == "/login":
                # The Access page is the hub's SPA, which sets the CSRF cookie (`ensure_csrf_cookie`).
                return self._send(200, "<p>Access</p>", content_type="text/html",
                                  headers=[("Set-Cookie", f"csrftoken={HUB_CSRF}; Path=/; SameSite=Lax")])
            if rest == "/auth/entry":
                if self.cookies().get("sessionid") not in HELD:
                    return self._send(200, {"held": False})
                device = {"name": OTHER_DEVICE, "agent": OTHER_DEVICE, "last_user": "Reviewer", "duties": []}
                return self._send(200, {"held": True, "covered": DEVICES_COVERED, "devices": [device],
                                        "plan_url": f"{self.origin()}/hubs/{slug}/plans"})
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
                    HELD[f"held-entry-{opened}"] = form.get("next", "/")
                    return self._redirect(
                        f"/hub/{slug}/login?{urlencode({'entry': 'held', 'next': form.get('next', '/')})}",
                        ("Set-Cookie", f"sessionid=held-entry-{opened}; Path=/; HttpOnly; SameSite=Lax"),
                    )
                # `next` is a path of the hub (the hub's safe_next): here, under its prefix.
                return self._redirect(f"/hub/{slug}{form.get('next', '/')}", *self._open_session())
            if rest == "/auth/entry" and slug in LIVE:
                return self._enter_anyway()
            if rest == "/auth/logout" and slug in LIVE:
                if self._csrf_refused():
                    return
                if scenario.get("logout_status"):
                    return self._send(scenario["logout_status"], "<h1>Server Error</h1>", content_type="text/html")
                OPEN.discard(self.cookies().get("sessionid"))
                count_sessions()
                return self._redirect(f"{self.origin()}/logout")
        self._send(404, {"detail": "nope"})

    def _open_session(self):
        """A new session of the hub, as Django's login: the session cookie, and the CSRF token it rotates."""
        global opened
        opened += 1
        session = f"{HUB_SESSION}-{opened}"
        OPEN.add(session)
        count_sessions()
        return (
            ("Set-Cookie", f"sessionid={session}; Path=/; HttpOnly; SameSite=Lax"),
            ("Set-Cookie", f"csrftoken={HUB_CSRF}; Path=/; SameSite=Lax"),
        )

    def _enter_anyway(self):
        """`POST /auth/entry`: the held entry goes in, signing out the devices past the plan's cover."""
        if self._csrf_refused():
            return None
        next_path = HELD.pop(self.cookies().get("sessionid"), None)
        if next_path is None:
            return self._send(404, {"error": {"code": "base.entry_not_held", "message": "Enter again."}})
        refused = scenario.get("entry_refused")
        if refused:
            return self._send(403, {"error": {"code": refused, "message": "Refused."}})
        while len(OPEN) >= DEVICES_COVERED:
            OPEN.pop()
        return self._send(200, {"next": next_path}, headers=self._open_session())

    def log_message(self, *a):
        pass


srv = HTTPServer(("127.0.0.1", 0), H)
with open(port_file, "w") as fh:
    fh.write(str(srv.server_address[1]))
srv.serve_forever()
