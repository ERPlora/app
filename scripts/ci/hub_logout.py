"""The Play reviewer preflight signs out of the hub it entered, whatever its verdict.

The review business is on a plan that covers one device at a time. A session the control leaves open
holds the next entry with the account (the next release's run, or Google's reviewer) at the hub's
Access page, which asks whether to sign the other device out; the control read that as
`hub_session_refused`.

The hub's logout is Django's (`base/auth_views.py`): POST only, behind its CSRF check (`csrf_headers`), as its
page sends it.

`hub` is the preflight's browser on the hub: `send(url, *, form=None, headers=None, accept=…)`
answers with `.status` and `.json()`, and `cookie(name)` reads its jar.
"""

from __future__ import annotations

from contextlib import contextmanager
from urllib.parse import urlsplit

LOGOUT_PATH = "/auth/logout"
ME_PATH = "/api/me"
REDIRECTS = (301, 302, 303, 307, 308)


def signed_in(hub, hub_url: str) -> bool:
    me = hub.send(f"{hub_url}{ME_PATH}").json()
    return isinstance(me, dict) and bool(me.get("user"))


def csrf_headers(hub, hub_url: str) -> dict:
    """What Django's CSRF check wants on an unsafe request to the hub: its `csrftoken` cookie sent back as
    `X-CSRFToken`, and the hub's own origin (scheme and host, never a path) as `Origin`."""
    parts = urlsplit(hub_url)
    return {"X-CSRFToken": hub.cookie("csrftoken") or "", "Origin": f"{parts.scheme}://{parts.netloc}"}


def sign_out(hub, hub_url: str) -> str | None:
    """Closes the hub's session if one is open. `None` when none is left; else why it stays open.
    A session the control never opened (an entry held by another device) is not its to close."""
    if not signed_in(hub, hub_url):
        return None
    answer = hub.send(f"{hub_url}{LOGOUT_PATH}", form={}, headers=csrf_headers(hub, hub_url), accept="text/html")
    if answer.status in REDIRECTS:
        return None
    if answer.status == 0:
        return f"{hub_url}{LOGOUT_PATH} does not answer: {answer.body}"
    return f"{hub_url}{LOGOUT_PATH} answers HTTP {answer.status}"


@contextmanager
def signed_out_at_the_end(hub, hub_url: str, fail):
    """Runs the steps inside the hub, then signs out, even when a step went red. A sign-out that fails
    is its own red, `hub_session_left_open`, through the preflight's `fail(code, message)`."""
    try:
        yield
    finally:
        left_open = sign_out(hub, hub_url)
        if left_open:
            fail(
                "hub_session_left_open",
                f"the control could not close its session on the hub ({left_open}). While it stays "
                "open, the business's only device is taken: the reviewer's entry stops at the hub's "
                "Access page asking to sign the other device out. Sign the review account out of the "
                "hub before sending.",
            )
