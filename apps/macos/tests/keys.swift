// Dokey for macOS - key sender for the real typing test (typing-ci.sh).
// Copyright (c) 2026 Do Huy Toan. All rights reserved.
//
// Posts key presses the way a keyboard does (at the HID event tap, US layout),
// so they pass through Dokey's event tap like keys typed by hand. A capital
// letter presses the Shift key itself around the letter, as a hand does: a
// letter that only carries the Shift flag reaches an event tap with the case of
// the key before it.
//
//   keys trusted          prints yes or no: may this process post and read keys?
//   keys front            prints the bundle id of the app in front
//   keys read             prints the text of the focused text box of that app
//   keys type <text>      types the text; {bs} {ret} {esc} {tab} are named keys
//   keys cmd <letter>     presses Command with a letter
//   keys key <name>       presses one named key

import ApplicationServices
import Cocoa

let letters: [Character: CGKeyCode] = [
    "a": 0, "s": 1, "d": 2, "f": 3, "h": 4, "g": 5, "z": 6, "x": 7, "c": 8, "v": 9, "b": 11, "q": 12,
    "w": 13, "e": 14, "r": 15, "y": 16, "t": 17, "1": 18, "2": 19, "3": 20, "4": 21, "6": 22, "5": 23,
    "=": 24, "9": 25, "7": 26, "-": 27, "8": 28, "0": 29, "]": 30, "o": 31, "u": 32, "[": 33, "i": 34,
    "p": 35, "l": 37, "j": 38, "'": 39, "k": 40, ";": 41, "\\": 42, ",": 43, "/": 44, "n": 45, "m": 46,
    ".": 47, " ": 49, "`": 50,
]
let named: [String: CGKeyCode] = ["bs": 51, "ret": 36, "esc": 53, "tab": 48, "left": 123, "right": 124]
let shiftKey: CGKeyCode = 56
let commandKey: CGKeyCode = 55

let delayMs = Int(ProcessInfo.processInfo.environment["KEY_DELAY_MS"] ?? "") ?? 30
let source = CGEventSource(stateID: .hidSystemState)

func pause(_ ms: Int) {
    if ms > 0 { usleep(UInt32(ms * 1000)) }
}

func post(_ code: CGKeyCode, down: Bool, flags: CGEventFlags) {
    guard let event = CGEvent(keyboardEventSource: source, virtualKey: code, keyDown: down) else {
        fputs("cannot create a key event\n", stderr)
        exit(1)
    }
    event.flags = flags
    event.post(tap: .cghidEventTap)
    pause(delayMs / 2)
}

/// Presses one key; with a modifier, the modifier key goes down before it and up after it.
func press(_ code: CGKeyCode, holding modifier: (key: CGKeyCode, flag: CGEventFlags)? = nil) {
    let flags = modifier?.flag ?? []
    if let modifier = modifier { post(modifier.key, down: true, flags: modifier.flag) }
    post(code, down: true, flags: flags)
    post(code, down: false, flags: flags)
    if let modifier = modifier { post(modifier.key, down: false, flags: []) }
    pause(delayMs)
}

func fail(_ message: String) -> Never {
    fputs(message + "\n", stderr)
    exit(2)
}

let arguments = Array(CommandLine.arguments.dropFirst())
switch arguments.first ?? "" {
case "trusted":
    print(AXIsProcessTrusted() ? "yes" : "no")
case "front":
    print(NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? "none")
case "read":
    // Through the Accessibility API, not the clipboard: newer systems guard the clipboard.
    guard let app = NSWorkspace.shared.frontmostApplication else { fail("no app is in front") }
    let application = AXUIElementCreateApplication(app.processIdentifier)
    var focused: CFTypeRef?
    guard AXUIElementCopyAttributeValue(application, kAXFocusedUIElementAttribute as CFString, &focused) == .success,
        let element = focused
    else { fail("the app in front has no focused element") }
    var value: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element as! AXUIElement, kAXValueAttribute as CFString, &value) == .success,
        let text = value as? String
    else { fail("the focused element has no text") }
    print(text, terminator: "")
case "type":
    let text = arguments.dropFirst().joined(separator: " ")
    var index = text.startIndex
    while index < text.endIndex {
        let ch = text[index]
        if ch == "{", let close = text[index...].firstIndex(of: "}") {
            let name = String(text[text.index(after: index)..<close])
            guard let code = named[name] else { fail("unknown key {\(name)}") }
            press(code)
            index = text.index(after: close)
            continue
        }
        guard let code = letters[Character(ch.lowercased())] else { fail("cannot type \(ch)") }
        press(code, holding: ch.isUppercase ? (shiftKey, .maskShift) : nil)
        index = text.index(after: index)
    }
case "cmd":
    guard let ch = arguments.dropFirst().first?.first, let code = letters[ch] else { fail("usage: keys cmd <letter>") }
    press(code, holding: (commandKey, .maskCommand))
case "key":
    guard let name = arguments.dropFirst().first, let code = named[name] else { fail("usage: keys key <name>") }
    press(code)
default:
    fail("usage: keys trusted | front | read | type <text> | cmd <letter> | key <name>")
}
