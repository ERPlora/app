#!/usr/bin/env bash
# Fails when an Android App Bundle carries no native debug symbols: Google Play then warns on the
# upload and shows native crashes and ANRs without function names.
#
# Usage: aab-debug-symbols.sh <path to .aab>
set -euo pipefail

SYMBOLS_DIR="BUNDLE-METADATA/com.android.tools.build.debugsymbols/"

aab="${1:-}"
[ -n "$aab" ] || { echo "usage: $0 <path to .aab>" >&2; exit 2; }
[ -f "$aab" ] || { echo "::error::no such App Bundle: $aab"; exit 1; }

# The listing is read into a variable first: `unzip | grep -q` would fail on SIGPIPE under pipefail.
listing=$(unzip -Z1 "$aab" 2>&1) || { echo "::error::cannot read $aab as a zip: $listing"; exit 1; }
symbols=$(grep -E '^BUNDLE-METADATA/com\.android\.tools\.build\.debugsymbols/[^/]+/[^/]+\.(sym|dbg)$' <<<"$listing" || true)

if [ -z "$symbols" ]; then
    echo "::error::$aab has no native debug symbols under $SYMBOLS_DIR — Google Play would warn and could not symbolicate native crashes. The release build type has to set ndk.debugSymbolLevel, and the Gradle plugin has to be able to strip the libraries."
    exit 1
fi
echo "Native debug symbols in $aab:"
echo "$symbols"
