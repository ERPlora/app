#!/usr/bin/env python3
"""How `publish-play` checks the Google review account before an upload.

erplora.com's sign-in takes no scripted sign-in (bot protection and reCAPTCHA), so the preflight's
login is refused whatever state the account is in. Before a release a person signs in with the
review account in a normal browser, sees it reach its business and the hub open, and sets the repo
Variable `PLAY_REVIEWER_CHECKED_VERSION` to that version.

When it equals the version being published (`VERSION`) exactly, the scripted sign-in is skipped and
only what needs no sign-in runs: the hub of `PLAY_REVIEWER_HUB` answers `/readyz`. Any other value,
or none, runs the whole `play-reviewer-preflight.py`, which fails when the account does not get in.
The comparison is strict: `v1.2.3` or ` 1.2.3 ` is not `1.2.3`, so a confirmation expires with each
version and a sloppy one runs the preflight, with both values in the log.

Usage:  PLAY_REVIEWER_CHECKED_VERSION=… VERSION=… python3 scripts/ci/play-reviewer-check.py
Test:   `scripts/tests/play-reviewer-check.test.sh`.
"""

from __future__ import annotations

import importlib.util
import os

PREFLIGHT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "play-reviewer-preflight.py")


def checked_by_a_person(checked: str, version: str) -> bool:
    return bool(version) and checked == version


def load_preflight():
    spec = importlib.util.spec_from_file_location("play_reviewer_preflight", PREFLIGHT)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def check_hub_only(preflight, version: str) -> None:
    slug = os.environ.get("PLAY_REVIEWER_HUB", "").strip()
    if not slug:
        preflight.fail(
            "missing_credentials",
            "PLAY_REVIEWER_HUB missing: without the review account's hub its /readyz cannot be checked.",
        )
    hub_url = preflight.HUB_URL.replace("{slug}", slug).rstrip("/")
    preflight.check_hub_up(preflight.Browser(), hub_url)
    print(
        f"OK: reviewer account checked by a person for {version} (PLAY_REVIEWER_CHECKED_VERSION), so "
        f"the scripted sign-in is skipped; {hub_url}/readyz answers ok."
    )


def main() -> None:
    checked = os.environ.get("PLAY_REVIEWER_CHECKED_VERSION", "")
    version = os.environ.get("VERSION", "")
    preflight = load_preflight()
    if checked_by_a_person(checked, version):
        check_hub_only(preflight, version)
        return
    if checked:
        print(
            f"PLAY_REVIEWER_CHECKED_VERSION is {checked!r}, not the version published {version!r}: "
            "the scripted sign-in runs."
        )
    preflight.main()


if __name__ == "__main__":
    main()
