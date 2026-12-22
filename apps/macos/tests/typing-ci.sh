#!/bin/bash
# Dokey for macOS - real typing test for a CI runner.
# Copyright (c) 2026 Do Huy Toan. All rights reserved.
#
# Starts the built Dokey.app, types Telex keys into TextEdit as a keyboard would
# (keys.swift posts them at the HID event tap) and reads the text back through
# the clipboard. It needs a logged-in desktop and the Accessibility permission
# for the process that runs it; GitHub's macOS runners grant both.
#
#   apps/macos/tests/typing-ci.sh apps/macos/build/Dokey.app [output folder]
#
# Exit code: 0 passed, 1 Dokey typed something wrong, 3 the test could not run
# on this machine (no permission, or keys do not reach TextEdit).
set -u

APP="${1:?usage: typing-ci.sh <Dokey.app> [output folder]}"
OUT="${2:-${TMPDIR:-/tmp}/dokey-typing}"
HERE="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$OUT"
: > "$OUT/result.txt"
K="$OUT/keys"
DOKEY_PID=""

note() { echo "$*" | tee -a "$OUT/result.txt"; }

finish() {
    cp "$HOME/Library/Logs/Dokey.log" "$OUT/Dokey.log" 2>/dev/null
    screencapture -x "$OUT/screen.png" 2>/dev/null
    [ -n "$DOKEY_PID" ] && kill "$DOKEY_PID" 2>/dev/null
    pkill -9 -x TextEdit 2>/dev/null
    note "RESULT: $1"
    exit "$2"
}

xcrun swiftc -O -o "$K" "$HERE/keys.swift" || { note "The key sender did not build."; finish "CANNOT RUN" 3; }

sw_vers | tee -a "$OUT/result.txt"
note "Machine: $(uname -m)"
TRUSTED="$("$K" trusted)"
note "Accessibility permission for this process: $TRUSTED"

# Nothing but Dokey may change what is typed.
for name in NSAutomaticSpellingCorrectionEnabled NSAutomaticCapitalizationEnabled NSAutomaticPeriodSubstitutionEnabled \
    NSAutomaticQuoteSubstitutionEnabled NSAutomaticDashSubstitutionEnabled NSAutomaticTextCompletionEnabled; do
    defaults write -g "$name" -bool false
done
defaults write com.apple.TextEdit RichText -int 0
defaults write com.apple.TextEdit NSShowAppCentricOpenPanelInsteadOfUntitledFile -bool false
for name in CheckSpellingWhileTyping CorrectSpellingAutomatically SmartQuotes SmartDashes TextReplacement; do
    defaults write com.apple.TextEdit "$name" -bool false
done

focus_textedit() {
    open -a TextEdit
    sleep 3
    note "App in front: $("$K" front)"
}

read_text() {
    pbcopy < /dev/null
    "$K" cmd a
    sleep 0.3
    "$K" cmd c
    sleep 0.4
    pbpaste
}

clear_text() {
    "$K" cmd a
    sleep 0.2
    "$K" key bs
    sleep 0.3
}

# --- Control: without Dokey the keys must arrive as typed.
focus_textedit
clear_text
"$K" type "tieengs vieetj"
sleep 0.5
CONTROL="$(read_text)"
note "Control without Dokey: \"$CONTROL\""
if [ "$CONTROL" != "tieengs vieetj" ]; then
    note "Keys do not reach TextEdit on this machine, so Dokey cannot be tested here."
    finish "CANNOT RUN" 3
fi

# --- Dokey: Vietnamese, Telex, spelling check on (the defaults), no update check.
defaults write com.dhtoan.dokey.mac vietnamese -bool true
defaults write com.dhtoan.dokey.mac autoCheckUpdates -bool false
defaults write com.dhtoan.dokey.mac debugLog -bool true
rm -f "$HOME/Library/Logs/Dokey.log"
"$APP/Contents/MacOS/Dokey" > "$OUT/dokey-output.txt" 2>&1 &
DOKEY_PID=$!
sleep 7
if ! kill -0 "$DOKEY_PID" 2>/dev/null; then
    note "Dokey quit right after it was started:"
    cat "$OUT/dokey-output.txt" | tee -a "$OUT/result.txt"
    DOKEY_PID=""
    finish "FAILED" 1
fi
focus_textedit

PASSED=0
FAILED=0
FIRST=""
run_case() { # keys, expected text
    clear_text
    "$K" type "$1"
    sleep 0.6
    local got
    got="$(read_text)"
    [ -z "$FIRST" ] && FIRST="$got"
    if [ "$got" = "$2" ]; then
        PASSED=$((PASSED + 1))
        note "ok    $1  ->  $got"
    else
        FAILED=$((FAILED + 1))
        note "FAIL  $1  ->  \"$got\" (expected \"$2\")"
    fi
}

run_case "tieengs vieetj" "tiếng việt"
if [ "$FIRST" = "tieengs vieetj" ]; then
    note "Dokey changed nothing: its event tap is not running."
    if [ "$TRUSTED" != "yes" ]; then
        note "This process has no Accessibility permission, so the tap cannot start here."
        finish "CANNOT RUN" 3
    fi
    finish "FAILED" 1
fi
run_case "dduowngf veef nhaf" "đường về nhà"
run_case "nguowif vieetj nam" "người việt nam"
run_case "toor quoosc, quoosc gia" "tổ quốc, quốc gia"
run_case "bawcs kanj, mee koong" "bắc kạn, mê kông"
run_case "khuyeens khichs tieets kieemj ddieenj nuowcs" "khuyến khích tiết kiệm điện nước"
run_case "hoaf thuaanj, khoer manhj, thuyr tinh" "hoà thuận, khoẻ mạnh, thuỷ tinh"
# The space ends the last word: only then does "keep" go back from "kêp".
run_case "windows chrome google data root keep " "windows chrome google data root keep "
run_case "vieetj{bs}t nam" "việt nam"
run_case "tieengs{bs}{bs}ng" "tiếng"
run_case "Vieetj Nam, DDaf Nawngx" "Việt Nam, Đà Nẵng"
run_case "nuowc {bs}s" "nước"
run_case "2026 laf nawm moiws" "2026 là năm mới"

note "$PASSED passed, $FAILED failed."
[ "$FAILED" -eq 0 ] && finish "PASSED" 0
finish "FAILED" 1
