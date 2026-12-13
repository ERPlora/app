#!/usr/bin/env bash
# Contract of the native debug symbols of the Android release — run with:
#   bash scripts/tests/android-debug-symbols-config.test.sh [--workflow <path>] [--gradle <path>]
#
# Google Play warns on every upload whose App Bundle has native code and no debug symbols. The
# Android Gradle plugin adds them to the bundle when the release build type sets
# `ndk.debugSymbolLevel`, but only if it can strip the library: with `keepDebugSymbols` reaching
# the release variant, or without the NDK it was told to use, it extracts nothing and says so only
# at info level. The release checks the real bundle before anything goes to Play
# (`scripts/ci/aab-debug-symbols.sh`, tested in `aab-debug-symbols.test.sh`).
set -uo pipefail

script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
repo_root=$(CDPATH='' cd -- "$script_dir/../.." && pwd)
workflow="$repo_root/.github/workflows/tauri-release.yml"
gradle="$repo_root/src-tauri/gen/android/app/build.gradle.kts"

while [ $# -gt 0 ]; do
    case "$1" in
        --workflow) workflow="$2"; shift 2 ;;
        --gradle) gradle="$2"; shift 2 ;;
        *) printf 'usage: %s [--workflow <path>] [--gradle <path>]\n' "$0" >&2; exit 2 ;;
    esac
done

if ! python3 -c 'import yaml' 2>/dev/null; then
    printf 'FAIL: python3 with PyYAML is required (apt: python3-yaml)\n' >&2
    exit 1
fi

WORKFLOW="$workflow" GRADLE="$gradle" python3 - <<'PY'
import os
import re
import sys

import yaml

failures = []


def check(name, ok, detail=""):
    print(f"  {'✓' if ok else '✗'} {name}")
    if not ok:
        failures.append(f"{name}{': ' + detail if detail else ''}")


def block(text, opener):
    """The body between the braces that follow `opener`, or "" when it is not there."""
    start = text.find(opener)
    if start < 0 or text.find("{", start) < 0:
        return ""
    depth, begin = 0, text.find("{", start)
    for i in range(begin, len(text)):
        depth += {"{": 1, "}": -1}.get(text[i], 0)
        if depth == 0:
            return text[begin + 1 : i]
    return ""


kts = "\n".join(re.sub(r"//.*", "", line) for line in open(os.environ["GRADLE"], encoding="utf-8"))
release = block(kts, 'getByName("release")')
check('the release build type sets ndk { debugSymbolLevel = "SYMBOL_TABLE" or "FULL" }',
      re.search(r'debugSymbolLevel\s*=\s*"(SYMBOL_TABLE|FULL)"', block(release, "ndk")) is not None)
debug_only = block(kts, 'withBuildType("debug")')
check("keepDebugSymbols is set only for the debug variant (androidComponents, withBuildType)",
      kts.count("keepDebugSymbols") == debug_only.count("keepDebugSymbols"),
      f"{kts.count('keepDebugSymbols')} in the file, {debug_only.count('keepDebugSymbols')} under withBuildType(\"debug\")")

text = open(os.environ["WORKFLOW"], encoding="utf-8").read()
steps = (yaml.safe_load(text).get("jobs") or {}).get("build-android", {}).get("steps") or []
runs = [str(s.get("run", "")) for s in steps]
installed = re.findall(r'"ndk;([0-9.]+)"', "\n".join(runs))
declared = re.findall(r'^\s*ndkVersion\s*=\s*"([0-9.]+)"', block(kts, "\nandroid {"), re.M)
check("ndkVersion is the NDK the release installs (the Gradle plugin does not read NDK_HOME)",
      bool(declared) and declared == installed[:1], f"ndkVersion {declared}, installed {installed}")


def first(pred):
    return next((i for i, s in enumerate(steps) if pred(s)), -1)


build = first(lambda s: "cargo tauri android build" in str(s.get("run", "")) and "--aab" in str(s.get("run", "")))
stage = first(lambda s: s.get("name") == "Stage artifacts")
guard = first(lambda s: "scripts/ci/aab-debug-symbols.sh dist/erplora-app.aab" in str(s.get("run", "")))
upload = first(lambda s: str(s.get("uses", "")).startswith("actions/upload-artifact"))
check("build-android checks the staged dist/erplora-app.aab with scripts/ci/aab-debug-symbols.sh", guard >= 0)
check("…after the bundle is built and staged", -1 < build < guard and -1 < stage < guard,
      f"build {build}, stage {stage}, check {guard}")
check("…before the artifact Google Play receives is uploaded", -1 < guard < upload, f"check {guard}, upload {upload}")
check("…and it can never be skipped or let through",
      guard >= 0 and "if" not in steps[guard] and not steps[guard].get("continue-on-error"))

if failures:
    print("\nFAIL:\n  " + "\n  ".join(failures))
    sys.exit(1)
print("\nall checks passed")
PY
