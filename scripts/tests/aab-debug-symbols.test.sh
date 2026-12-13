#!/usr/bin/env bash
# Tests for scripts/ci/aab-debug-symbols.sh — the release stops before Google Play when the App
# Bundle carries no native debug symbols.
#
# Run:  bash scripts/tests/aab-debug-symbols.test.sh
#
# Without them Play warns on every upload («This App Bundle contains native code, and you've not
# uploaded debug symbols») and shows native crashes and ANRs without function names. The Android
# Gradle plugin puts them inside the bundle, one `<abi>/<library>.so.sym` (SYMBOL_TABLE) or
# `.so.dbg` (FULL) under `BUNDLE-METADATA/com.android.tools.build.debugsymbols/`, and Play reads
# them from there.
set -uo pipefail

script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
repo_root=$(CDPATH='' cd -- "$script_dir/../.." && pwd)
SCRIPT="$repo_root/scripts/ci/aab-debug-symbols.sh"
SYMBOLS="BUNDLE-METADATA/com.android.tools.build.debugsymbols"
LIB="base/lib/arm64-v8a/liberplora_tauri_lib.so"

pass=0
fail=0
ok()  { printf '  \033[32m✓\033[0m %s\n' "$1"; pass=$((pass + 1)); }
bad() { printf '  \033[31m✗\033[0m %s\n     %s\n' "$1" "$2"; fail=$((fail + 1)); }

run() { out=$(bash "$SCRIPT" "$@" 2>&1); status=$?; }
expect_status() { if [ "$status" -eq "$2" ]; then ok "$1"; else bad "$1" "exit $status (wanted $2): $out"; fi; }
expect_says()   { case "$out" in *"$2"*) ok "$1";; *) bad "$1" "never mentions '$2'. It said: $out";; esac; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# A bundle with the given entries; a name ending in `/` is a directory entry.
bundle() {
    local path="$work/$1"; shift
    python3 - "$path" "$@" <<'PY'
import sys
import zipfile

with zipfile.ZipFile(sys.argv[1], "w") as aab:
    aab.writestr("BundleConfig.pb", b"")
    for name in sys.argv[2:]:
        aab.writestr(name, b"" if name.endswith("/") else b"\x7fELF")
PY
    printf '%s' "$path"
}

echo
echo "aab-debug-symbols.sh (no App Bundle reaches Google Play without its native debug symbols)"
echo

if [ -f "$SCRIPT" ]; then
    ok "scripts/ci/aab-debug-symbols.sh exists"
else
    bad "scripts/ci/aab-debug-symbols.sh exists" "not found: $SCRIPT"
    printf '\n\033[31m%s\033[0m\n\n' "the script is missing — nothing else can be tested"
    exit 1
fi

run "$(bundle table.aab "$LIB" "$SYMBOLS/arm64-v8a/liberplora_tauri_lib.so.sym")"
expect_status "symbol tables in the bundle (SYMBOL_TABLE) → exit 0" 0
expect_says "…and it lists them" "$SYMBOLS/arm64-v8a/liberplora_tauri_lib.so.sym"

run "$(bundle full.aab "$LIB" "$SYMBOLS/arm64-v8a/liberplora_tauri_lib.so.dbg")"
expect_status "full debug information in the bundle (FULL) → exit 0" 0

run "$(bundle none.aab "$LIB" "BUNDLE-METADATA/com.android.tools.build.obfuscation/proguard.map")"
expect_status "native code without debug symbols → exit 1" 1
expect_says "…as an error annotation" "::error::"
expect_says "…naming the setting that adds them" "debugSymbolLevel"

run "$(bundle empty-dir.aab "$LIB" "$SYMBOLS/" "$SYMBOLS/arm64-v8a/")"
expect_status "the symbols folder with no symbol file in it → exit 1" 1

run "$work/missing.aab"
expect_status "no bundle at that path → exit 1" 1
expect_says "…as an error annotation naming the path" "::error::no such App Bundle: $work/missing.aab"

printf 'not a zip' > "$work/broken.aab"
run "$work/broken.aab"
expect_status "a file that is not a zip → exit 1" 1
expect_says "…as an error annotation" "::error::"

run
expect_status "no argument → usage error (exit 2), never a green that checked nothing" 2

echo
printf 'passed: %d   failed: %d\n\n' "$pass" "$fail"
[ "$fail" -eq 0 ]
