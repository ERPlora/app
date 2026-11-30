#!/usr/bin/env bash
# Behaviour test of the offline page (`shell-dist/index.html`) in a real Chrome, headless.
#
# The page is what the till shows when the network is gone, and «Try again» is its only control.
# Every tap has to be seen: first «Checking the connection…» with the button off, then the result
# with the button back on. Without a network the shell's probe fails in a few milliseconds, so the
# checking state has to stay up for a moment on its own, or a second tap changes nothing on screen.
#
# The shell's answer is stubbed as "still offline", and the status line is read at 300 ms and at
# 3 s of Chrome's virtual time, in English and in Spanish. A read of the page's source cannot catch
# what this catches: a top-level `var status` is the browser's own `window.status`, which turns the
# element into a string and leaves the status line empty for good.
#
# Needs Chrome or Chromium: the CI image has `google-chrome`; elsewhere, set CHROME=<binary>.
# Run:  bash scripts/tests/offline-page.test.sh
set -uo pipefail

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
page="$script_dir/../../shell-dist/index.html"

find_chrome() {
  local candidate
  for candidate in "${CHROME:-}" google-chrome google-chrome-stable chromium chromium-browser \
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"; do
    if [ -n "$candidate" ] && command -v "$candidate" >/dev/null 2>&1; then
      command -v "$candidate"
      return 0
    fi
  done
  return 1
}

if ! chrome=$(find_chrome); then
  echo "FAIL: no Chrome or Chromium found; set CHROME=<binary>"
  exit 1
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# The page's own sentence for <key>: its catalogue lists `en` first and `es` second.
copy() {
  local row=1
  [ "$2" = es ] && row=2
  sed -n "s/^ *$1: \"\(.*\)\",\{0,1\}$/\1/p" "$page" | sed -n "${row}p"
}

# Loads the page with the device language set to <lang> and the shell stubbed, taps «Try again» on
# load and prints what the status line and the button say at 300 ms and at 3 s.
readings() {
  local lang=$1 harness="$work/page-$1.html"
  local stub="<script>Object.defineProperty(navigator, 'language', { get: function () { return '$lang'; } });
window.__TAURI__ = { core: { invoke: function () { return Promise.resolve(false); } } };</script>"
  local probe='<script>addEventListener("load", function () {
  var button = document.getElementById("retry");
  var line = document.getElementById("status");
  function read(at) { document.body.setAttribute("data-at-" + at, (button.disabled ? "off|" : "on|") + line.textContent); }
  button.click();
  setTimeout(function () { read(300); }, 300);
  setTimeout(function () { read(3000); }, 3000);
});</script>'
  local html
  html=$(cat "$page")
  html=${html/<head>/<head>$stub}
  html=${html/<\/body>/$probe</body>}
  printf '%s\n' "$html" >"$harness"
  "$chrome" --headless --disable-gpu --no-sandbox --no-first-run --no-default-browser-check \
    --user-data-dir="$work/profile-$lang" --virtual-time-budget=5000 \
    --dump-dom "file://$harness" 2>/dev/null
}

failures=0
check() {
  local label=$1 dom=$2 at=$3 want=$4 got
  got=$(printf '%s' "$dom" | grep -o "data-at-$at=\"[^\"]*\"" | sed "s/^data-at-$at=\"//; s/\"$//")
  if [ "$got" = "$want" ]; then
    echo "ok   $label"
  else
    echo "FAIL $label: expected «${want}», got «${got}»"
    failures=$((failures + 1))
  fi
}

for lang in en es; do
  checking=$(copy checking "$lang")
  still=$(copy still_offline "$lang")
  if [ -z "$checking" ] || [ -z "$still" ]; then
    echo "FAIL $lang: the page's catalogue has no checking/still_offline sentence"
    failures=$((failures + 1))
    continue
  fi
  dom=$(readings "$lang")
  check "$lang · a tap shows that it is checking, with the button off" "$dom" 300 "off|$checking"
  check "$lang · then says it is still offline, with the button back on" "$dom" 3000 "on|$still"
done

if [ "$failures" -gt 0 ]; then
  echo "offline-page: $failures failure(s)"
  exit 1
fi
echo "offline-page: every check passed"
