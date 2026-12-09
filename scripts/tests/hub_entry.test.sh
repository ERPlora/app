#!/usr/bin/env bash
# Unit test for `scripts/ci/hub_entry.py`: when another device holds the review business, the Play
# reviewer preflight takes the hub's «Enter anyway», as the reviewer does, instead of stopping.
# A fake browser answers what the hub would and records every request; the whole run against a
# fake SaaS and hub is `play-reviewer-preflight.test.sh`.
#
# Run:  bash scripts/tests/hub_entry.test.sh      Dependency-free: bash + python3's stdlib.
set -uo pipefail

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)

echo "the preflight enters anyway when another device holds the business"

PYTHONPATH="$repo_root/scripts/ci" python3 - <<'PY'
import contextlib, io, sys

from hub_entry import entered_if_held

HUB = "https://negocio.example.invalid"
ACCESS = f"{HUB}/login?entry=held&next=%2F"
results, failures = [], []


def check(name, condition, detail=""):
    results.append(condition)
    print(f"  {'✓' if condition else '✗'} {name}" + ("" if condition else f"\n     {detail}"))


class Answer:
    def __init__(self, status, body=None):
        self.status, self.body = status, body

    def json(self):
        return self.body


class FakeHub:
    """`GET /auth/entry` says `held`; the Access page sets `csrftoken`; `POST` answers `post_answer`."""

    def __init__(self, held=True, post_answer=Answer(200, {"next": "/"})):
        self.held, self.post_answer, self.csrf, self.sent = held, post_answer, None, []

    def cookie(self, name):
        return self.csrf if name == "csrftoken" else None

    def send(self, url, *, json_body=None, form=None, headers=None, accept="application/json"):
        self.sent.append((url, json_body is not None, dict(headers or {})))
        if url == ACCESS:
            self.csrf = "csrf-of-the-access-page"
            return Answer(200, "<p>Access</p>")
        if json_body is None:
            devices = [{"name": "Chrome · Android", "agent": "Chrome · Android"}]
            return Answer(200, {"held": True, "covered": 1, "devices": devices} if self.held else {"held": False})
        return self.post_answer


def fail(code, message):
    failures.append((code, message))
    sys.exit(1)


def run(hub):
    failures.clear()
    printed = io.StringIO()
    with contextlib.redirect_stdout(printed), contextlib.suppress(SystemExit):
        entered_if_held(hub, HUB, ACCESS, fail)
    return printed.getvalue()


hub = FakeHub(held=False)
said = run(hub)
check("no entry held → nothing posted, nothing said", not failures and not said and not [s for s in hub.sent if s[1]], f"{hub.sent} {said!r}")

hub = FakeHub()
said = run(hub)
posts = [(url, headers) for url, posted, headers in hub.sent if posted]
check("held → it enters anyway, green", not failures, f"{failures}")
check("…opening the Access page first, as the reviewer's browser does", [u for u, _, _ in hub.sent][1:2] == [ACCESS], f"{hub.sent}")
check("…then one POST to the hub's /auth/entry", [u for u, _ in posts] == [f"{HUB}/auth/entry"], f"{posts}")
headers = posts[0][1] if posts else {}
check("…with the Access page's csrftoken and the hub's own Origin",
      headers.get("X-CSRFToken") == "csrf-of-the-access-page" and headers.get("Origin") == HUB, f"{headers}")
check("…and it says which device it signed out", "Chrome · Android" in said, f"{said!r}")

secret = "a message the hub wrote"
run(FakeHub(post_answer=Answer(403, {"error": {"code": "base.user_inactive", "message": secret}})))
said = failures[0][1] if failures else ""
check("the hub refuses → red `hub_session_refused`", [c for c, _ in failures] == ["hub_session_refused"], f"{failures}")
check("…naming the HTTP code and the hub's error code, never its message",
      "403" in said and "base.user_inactive" in said and secret not in said, f"{said!r}")

run(FakeHub(post_answer=Answer(0, "connection refused")))
check("the hub does not answer → red, saying so", bool(failures) and "does not answer" in failures[0][1], f"{failures}")

failed = results.count(False)
print(f"\nFAIL: {failed} case(s) ({results.count(True)} ok)" if failed else f"\nOK: {len(results)} case(s)")
sys.exit(1 if failed else 0)
PY
