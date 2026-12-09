#!/usr/bin/env bash
# ─────────────────────────────────────────────────────────────────────────────
# Unit test for `scripts/ci/hub_logout.py`, the sign-out of the Play reviewer preflight.
#
# The review business covers one device at a time, so the control has to close the hub session it
# opened, whatever its verdict: one left open holds the next entry with the account. The hub's
# logout is Django's: POST only, the `csrftoken` cookie sent back as `X-CSRFToken`, and the hub's
# own origin (scheme and host, never a path) as `Origin`.
#
# A fake browser stands in for the control's: it answers what the hub would and records every
# request. The whole run against a fake SaaS and hub is `play-reviewer-preflight.test.sh`.
#
# Run:  bash scripts/tests/hub_logout.test.sh
# Dependency-free: bash + python3's stdlib.
# ─────────────────────────────────────────────────────────────────────────────
set -uo pipefail

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)

echo "the preflight signs out of the hub it entered"

PYTHONPATH="$repo_root/scripts/ci" python3 - <<'PY'
import sys

from hub_logout import sign_out, signed_out_at_the_end

HUB = "https://negocio.example.invalid"
results = []


def check(name, condition, detail=""):
    results.append(condition)
    mark = "\033[32m✓\033[0m" if condition else "\033[31m✗\033[0m"
    print(f"  {mark} {name}" + ("" if condition else f"\n     {detail}"))


class Answer:
    def __init__(self, status, body=None):
        self.status, self.body = status, body

    def json(self):
        return self.body


class FakeHub:
    """The control's browser on the hub: `/api/me` and `/auth/logout`, every request recorded."""

    def __init__(self, signed_in=True, logout_status=302, csrf="csrf-of-the-hub"):
        self.signed_in, self.logout_status, self.csrf = signed_in, logout_status, csrf
        self.sent = []

    def cookie(self, name):
        return self.csrf if name == "csrftoken" else None

    def send(self, url, *, json_body=None, form=None, headers=None, accept="application/json"):
        self.sent.append((url, form, headers or {}))
        if url.endswith("/api/me"):
            return Answer(200, {"user": {"id": "1"} if self.signed_in else None, "apps": []})
        if url.endswith("/auth/logout"):
            if self.logout_status in (301, 302, 303, 307, 308):
                self.signed_in = False
            return Answer(self.logout_status, None)
        return Answer(404, None)

    def posts(self):
        return [(url, headers) for url, form, headers in self.sent if form is not None]


hub = FakeHub(signed_in=False)
check("nobody signed in → nothing to close, nothing posted", sign_out(hub, HUB) is None and not hub.posts(),
      f"answer {sign_out(FakeHub(signed_in=False), HUB)!r}, posts {hub.posts()}")

hub = FakeHub()
left = sign_out(hub, HUB)
posts = hub.posts()
check("a session open → closed (nothing left open)", left is None, f"answer {left!r}")
check("…with one POST to the hub's /auth/logout", [url for url, _ in posts] == [f"{HUB}/auth/logout"], f"{posts}")
headers = posts[0][1] if posts else {}
check("…sending the hub's csrftoken back as X-CSRFToken", headers.get("X-CSRFToken") == "csrf-of-the-hub", f"{headers}")
check("…and the hub's own Origin", headers.get("Origin") == HUB, f"{headers}")

hub = FakeHub()
sign_out(hub, "http://127.0.0.1:9/hub/negocio")
origin = hub.posts()[0][1].get("Origin") if hub.posts() else None
check("the Origin is scheme and host, never the hub's path", origin == "http://127.0.0.1:9", f"Origin {origin!r}")

left = sign_out(FakeHub(logout_status=403), HUB)
check("the hub refuses the logout → it says so, naming the HTTP code", isinstance(left, str) and "403" in left,
      f"answer {left!r}")

failures = []


def fail(code, message):
    failures.append((code, message))
    sys.exit(1)


hub = FakeHub()
try:
    with signed_out_at_the_end(hub, HUB, fail):
        fail("hub_without_modules", "empty")
except SystemExit:
    pass
check("a red verdict still signs out", len(hub.posts()) == 1 and not hub.signed_in, f"posts {hub.posts()}")
check("…and stays the only red", [code for code, _ in failures] == ["hub_without_modules"], f"{failures}")

failures.clear()
hub = FakeHub(logout_status=500)
try:
    with signed_out_at_the_end(hub, HUB, fail):
        pass
except SystemExit:
    pass
codes = [code for code, _ in failures]
check("a session the hub will not close → red `hub_session_left_open`", codes == ["hub_session_left_open"], f"{failures}")
check("…naming the HTTP code", bool(failures) and "500" in failures[0][1], f"{failures}")

failed = results.count(False)
print(f"\nFAIL: {failed} case(s) ({results.count(True)} ok)" if failed else f"\nOK: {len(results)} case(s)")
sys.exit(1 if failed else 0)
PY
