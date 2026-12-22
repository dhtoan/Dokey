#!/bin/bash
# Dokey for macOS - real typing test for a CI runner.
# Copyright (c) 2026 Do Huy Toan. All rights reserved.
#
# Starts the built Dokey.app, types Telex and VNI keys into TextEdit as a
# keyboard would (keys.swift posts them at the HID event tap) and reads the text
# back through the Accessibility API, or through the clipboard where that fails.
# It needs a logged-in desktop and the Accessibility permission for the process
# that runs it; GitHub's macOS runners grant both.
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
K="${TMPDIR:-/tmp}/dokey-typing-keys"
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
    "$K" read 2>/dev/null && return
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

PASSED=0
FAILED=0
LAST=""
run_case() { # keys, expected text
    clear_text
    "$K" type "$1"
    sleep 0.6
    LAST="$(read_text)"
    if [ "$LAST" = "$2" ]; then
        PASSED=$((PASSED + 1))
        note "ok    $1  ->  $LAST"
    else
        FAILED=$((FAILED + 1))
        note "FAIL  $1  ->  \"$LAST\" (expected \"$2\")"
    fi
}

start_dokey() { # Vietnamese mode (true or false), input method (0 Telex, 1 VNI)
    if [ -n "$DOKEY_PID" ]; then
        kill "$DOKEY_PID" 2>/dev/null
        wait "$DOKEY_PID" 2>/dev/null
        DOKEY_PID=""
    fi
    defaults write com.dhtoan.dokey.mac vietnamese -bool "$1"
    defaults write com.dhtoan.dokey.mac inputMethod -int "$2"
    defaults write com.dhtoan.dokey.mac autoCheckUpdates -bool false
    defaults write com.dhtoan.dokey.mac debugLog -bool true
    "$APP/Contents/MacOS/Dokey" >> "$OUT/dokey-output.txt" 2>&1 &
    DOKEY_PID=$!
    sleep 7
    if ! kill -0 "$DOKEY_PID" 2>/dev/null; then
        note "Dokey quit right after it was started:"
        tee -a "$OUT/result.txt" < "$OUT/dokey-output.txt"
        DOKEY_PID=""
        finish "FAILED" 1
    fi
    focus_textedit
}

# --- Telex, with the spelling check on (the defaults).
rm -f "$HOME/Library/Logs/Dokey.log"
: > "$OUT/dokey-output.txt"
note "== Telex"
start_dokey true 0
run_case "tieengs vieetj" "tiếng việt"
if [ "$LAST" = "tieengs vieetj" ]; then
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
run_case "VIEETJ NAM, DDAWKS LAWKS" "VIỆT NAM, ĐẮK LẮK"
run_case "nuowc {bs}s" "nước"
run_case "2026 laf nawm moiws" "2026 là năm mới"
run_case "gox nhanh khoong nhayr chuwx" "gõ nhanh không nhảy chữ"

note "== VNI"
start_dokey true 1
run_case "tie61ng vie65t" "tiếng việt"
run_case "d9u7o7ng2 ve62 nha2" "đường về nhà"
run_case "quo61c gia, Ba81c Ka5n" "quốc gia, Bắc Kạn"
run_case "nam 2026, so61 10" "nam 2026, số 10"

note "== English mode"
start_dokey false 0
run_case "tieengs vieetj dduowngf" "tieengs vieetj dduowngf"

note "$PASSED passed, $FAILED failed."
[ "$FAILED" -eq 0 ] && finish "PASSED" 0
finish "FAILED" 1
