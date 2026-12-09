"""The Play reviewer preflight enters the hub anyway when another device holds the review business.

The review business is on a plan that covers one device at a time. While another device keeps its session open (the
reviewer's own Android, somebody checking the account), the jump into the hub opens no session: the hub holds the
entry and sends to its Access page, which names the device it would sign out and offers to enter anyway. The reviewer
takes that and gets in, so a held entry is no refusal: the control takes it too, and its sign-out at the end leaves the
business free for the reviewer.

The hub's `/auth/entry` (`base/entry_views.py`): `GET` says whether this browser holds an entry and which devices it
would sign out; `POST` enters anyway and opens the session, behind Django's CSRF check with the `csrftoken` cookie that
the Access page sets.

`hub` is the preflight's browser on the hub, as in `hub_logout`.
"""

from __future__ import annotations

import re

from hub_logout import csrf_headers

ENTRY_PATH = "/auth/entry"


def held_devices(hub, hub_url: str) -> list[str] | None:
    """The devices a held entry would sign out, by their name in the hub's «Devices»; `None` when none is held."""
    answer = hub.send(f"{hub_url}{ENTRY_PATH}").json()
    if not isinstance(answer, dict) or answer.get("held") is not True:
        return None
    devices = answer.get("devices") if isinstance(answer.get("devices"), list) else []
    return [str(d.get("name")) for d in devices if isinstance(d, dict) and d.get("name")]


def error_code(payload: object) -> str:
    """The hub's error code (`base.user_inactive`), never its message."""
    error = payload.get("error") if isinstance(payload, dict) else None
    code = error.get("code") if isinstance(error, dict) else None
    return f", `{code}`" if isinstance(code, str) and re.fullmatch(r"[a-z0-9_.]{1,64}", code) else ""


def enter_anyway(hub, hub_url: str, access_page: str) -> str | None:
    """The Access page's «Enter anyway»: `None` when the session opened; else why it did not."""
    hub.send(access_page, accept="text/html")
    answer = hub.send(f"{hub_url}{ENTRY_PATH}", json_body={}, headers=csrf_headers(hub, hub_url))
    if answer.status == 200:
        return None
    if answer.status == 0:
        return f"{hub_url}{ENTRY_PATH} does not answer: {answer.body}"
    return f"{hub_url}{ENTRY_PATH} answers HTTP {answer.status}{error_code(answer.json())}"


def entered_if_held(hub, hub_url: str, access_page: str, fail) -> None:
    """Enters anyway when the jump left the entry held at `access_page`, saying which device that signed out. When the
    hub will not let it in, the red is `hub_session_refused`, through the preflight's `fail(code, message)`."""
    devices = held_devices(hub, hub_url)
    if devices is None:
        return
    taken_by = ", ".join(devices) or "a device that has since left"
    refused = enter_anyway(hub, hub_url, access_page)
    if refused:
        fail(
            "hub_session_refused",
            f"another device holds the business ({taken_by}) and entering anyway did not work ({refused}): "
            "the reviewer would stop at the hub's Access page.",
        )
    print(f"Another device held the business ({taken_by}): entered anyway, as the reviewer would, signing it out.")
