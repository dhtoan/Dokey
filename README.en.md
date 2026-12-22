<div align="center">

<img src="docs/images/hero-en.webp" alt="Dokey: a Vietnamese input method for macOS and Windows. Right the first time, no jumbled letters, no lost letters" width="100%">

<br>

[![CI](https://github.com/dhtoan/Dokey/actions/workflows/ci.yml/badge.svg)](https://github.com/dhtoan/Dokey/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/dhtoan/Dokey?label=release&color=A855F7)](https://github.com/dhtoan/Dokey/releases/latest)
![macOS](https://img.shields.io/badge/macOS-10.13%2B-111111?logo=apple&logoColor=white)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-1.85%2B-000000?logo=rust&logoColor=white)
![Core](https://img.shields.io/badge/core-0%20dependencies%20%C2%B7%20no%20unsafe-2EA44F)
[![DOI](https://zenodo.org/badge/DOI/10.5281/zenodo.23888629.svg)](https://doi.org/10.5281/zenodo.23888629)
[![License](https://img.shields.io/badge/license-proprietary-B91C1C)](LICENSE)

# Dokey

### A Vietnamese input method for macOS and Windows. Right the first time, in every app.

[![Tiếng Việt](https://img.shields.io/badge/Ng%C3%B4n_ng%E1%BB%AF-Ti%E1%BA%BFng_Vi%E1%BB%87t-DA251D)](README.md)
[![English](https://img.shields.io/badge/Language-English-1F6FEB)](README.en.md)
[![한국어](https://img.shields.io/badge/%EC%96%B8%EC%96%B4-%ED%95%9C%EA%B5%AD%EC%96%B4-0F766E)](README.ko.md)

[**Download**](#download) &nbsp;·&nbsp; [Features](#features) &nbsp;·&nbsp; [What's new in 0.6](#dokey-06-rewritten-in-rust) &nbsp;·&nbsp; [Testing](#quality-and-testing) &nbsp;·&nbsp; [Developers](#for-developers) &nbsp;·&nbsp; [Support](#support-dokey)

</div>

---

**Dokey** is a free Vietnamese input method (keyboard) for **macOS** (Intel and Apple Silicon) and **Windows 10/11**. It supports **Telex** and **VNI**, plus experimental Korean 2-beolsik. After every key, Dokey rebuilds the whole word from the keys you typed and checks it against 4,246 Vietnamese syllables, so the text on screen always matches what you typed, including in Chrome, Edge, Claude and Electron apps.

Since 0.6 all of Dokey is written in **Rust**: the typing engine, the Windows app and the macOS app share one workspace and one test suite.

> [!NOTE]
> **0.6.1 is the official release.** Dokey 0.6 is a full rewrite in Rust, and people on 0.5.4 are offered the update inside the app. Before the release, the published installers themselves were typed into with real key events: the Windows app passed 338 cases on Windows 11, and the macOS app passed 20 cases in TextEdit on macOS 15 (Intel). On the Mac, typing has so far been checked automatically on GitHub's machines, not by a person using it every day, and on Apple Silicon there has been only one incomplete run; if you hit a bug, please [open an issue](https://github.com/dhtoan/Dokey/issues). See [What has been verified](#what-has-been-verified).

<table>
<tr>
<td align="center" width="25%"><b>4,246</b><br><sub>Vietnamese syllables<br>checked after every key</sub></td>
<td align="center" width="25%"><b>179,686</b><br><sub>round-trip checks<br>in Telex and VNI</sub></td>
<td align="center" width="25%"><b>5.5 million</b><br><sub>random key sequences compared<br>key by key with the 0.5.4 engine</sub></td>
<td align="center" width="25%"><b>0</b><br><sub>third-party libraries<br>in the typing engine</sub></td>
</tr>
</table>

<div align="center">
<img src="docs/images/dashboard.png" alt="The Dokey control panel on macOS" width="88%">
</div>

## Download

| Platform | Requirements | Install |
|---|---|---|
| **macOS** | Intel from macOS 10.13, Apple Silicon from macOS 11 | [One-line installer](#macos) or `Dokey-<version>.dmg` |
| **Windows** | Windows 10/11 on x86, x64 or ARM64 | `Dokey-<version>-Windows-Setup.exe` |

Everything is on the [Releases](https://github.com/dhtoan/Dokey/releases/latest) page. Each release ships a `SHA256SUMS.txt` file so you can check what you downloaded.

## Why Dokey

<div align="center">
<img src="docs/images/engine.webp" alt="The keys dduowngf pass through Dokey Core and become the word đường" width="100%">
</div>

The interface is in Vietnamese (and Korean on a Korean system); the labels below give the on-screen text in quotes.

Typing Vietnamese on a computer still runs into the same few problems: characters jump around in Chrome, letters go missing in the chat boxes of Electron apps, English words pick up accents, and the text on screen drifts away from what the input method remembers. Dokey was written from scratch to fix these at the root.

| Common problem | How Dokey handles it |
|---|---|
| Jumping or doubled characters when typing fast | The correction is injected right where the key is captured. The keys you type next, including Shift, Ctrl and Alt, are queued behind Dokey's text in the order you pressed them |
| Lost letters in Claude, Notion, the address bar | Dokey selects the old text and types over it in one go; it never reuses the key code of a key you are holding |
| Text on screen out of sync with the input method | After every key the whole word is rebuilt from the typed keys by a pure function |
| English words get accents (`windows` → wíndows) | The word is checked against 4,246 syllables; if it is not Vietnamese, the keys stay as typed |
| Backspace changes letters you did not delete | Backspace only removes the last character; Dokey steps in only when the tone mark has to move (`hoàn` ⌫ → hòa) |

## Features

<table>
<tr>
<td width="50%" valign="top">

**No jumping, no lost letters**<br>
Dokey sends keys only when the text really has to change. In browsers and Electron apps the old text is selected and typed over in one step.

</td>
<td width="50%" valign="top">

**Knows Vietnamese spelling**<br>
A mark is added only when the result is valid Vietnamese. Words like `windows`, `chrome` and `github` stay as typed.

</td>
</tr>
<tr>
<td valign="top">

**Free mark order**<br>
`tieengs`, `tienges` and `tiengse` all give **tiếng**; `dduocwj` and `dduowcj` both give **được**. Press a mark key twice to cancel it (`aaa` → aa).

</td>
<td valign="top">

**Correct tone placement**<br>
Modern style (hoà, khoẻ, thuý) or old style (hòa, khỏe, thúy). Telex, VNI, precomposed and combining Unicode.

</td>
</tr>
<tr>
<td valign="top">

**Remembers each app**<br>
Every app keeps its own English/Vietnamese mode, and there is an exclusion list. Switch with ⌃⇧ on Mac, Ctrl+Shift or Alt+Z on Windows.

</td>
<td valign="top">

**Faster typing**<br>
Text shortcuts (`vn` → Việt Nam), Quick Telex (`cc` → ch, `nn` → ng), undo with Esc (`tiếng` → tieesng).

</td>
</tr>
<tr>
<td valign="top">

**Easy to fix a word**<br>
After a word and one space, press Backspace to go back and change its marks. Delete the final consonant and the tone mark moves to the right place.

</td>
<td valign="top">

**Light and private**<br>
The engine has no third-party dependencies. Dokey records no keystrokes and sends no data anywhere.

</td>
</tr>
</table>

| Method | Examples |
|---|---|
| **Telex** | `dduowngf` → đường · `nguoiwf` → người · `Haxy` → Hãy · `quyeets` → quyết · `DDawks Lawks` → Đắk Lắk |
| **VNI** | `d9u7o7ng2` → đường · `Vie65t` → Việt |
| **Korean** (2-beolsik, experimental) | `gksrnr` → 한국 · `dkssudgktpdy` → 안녕하세요 |

## macOS

<table>
<tr>
<td width="50%"><img src="docs/images/typing.png" alt="The Typing page"></td>
<td width="50%"><img src="docs/images/apps.png" alt="The Apps page"></td>
</tr>
</table>

**Install.** Open Terminal and run the command below. The script downloads the latest release and installs it into Applications without a macOS warning:

```bash
gh release download -R dhtoan/Dokey --pattern install-macos.sh --dir /tmp --clobber && bash /tmp/install-macos.sh
```

Then turn Dokey on in **System Settings › Privacy & Security › Accessibility**. You can also download `Dokey-<version>.dmg` from [Releases](https://github.com/dhtoan/Dokey/releases/latest).

- One Universal binary for Intel and Apple Silicon.
- A **V/E** icon in the menu bar. Open Dokey.app for the control panel, which has a **Try typing** box (“Gõ thử”).
- Tells browsers, Electron apps/IDEs and ordinary apps apart and picks the right way to send keys. There is a **Slow machine compatibility** mode (“Tương thích máy chậm”).
- **Korean (2-beolsik, experimental):** menu bar › Typing language (“Ngôn ngữ gõ”) › 한국어. See [README.ko.md](README.ko.md).

<details>
<summary><b>Updating and uninstalling</b></summary>

**Updating.** Dokey checks for a new version when it starts and every few hours. Click **Update now** (“Cập nhật ngay”) in the notification, the menu bar or the control panel: Dokey downloads the new version, checks its SHA-256 and signature, replaces the old app and reopens. Turn this off on the Apps page (“Ứng dụng”) › **Check for updates automatically** (“Tự kiểm tra bản mới”). After an update, grant Accessibility again (remove Dokey from the list and add it back): each release has its own signature, so macOS treats it as a new app.

**Uninstalling.**

```bash
osascript -e 'tell application id "com.dhtoan.dokey.mac" to quit'
rm -rf /Applications/Dokey.app
defaults delete com.dhtoan.dokey.mac
rm -f ~/Library/LaunchAgents/com.dhtoan.dokey.mac.launcher.plist ~/Library/Logs/Dokey*.log
```

Then remove Dokey from **System Settings › Privacy & Security › Accessibility**.

</details>

Details: [apps/macos/README.md](apps/macos/README.md) (Vietnamese).

## Windows

<div align="center">
<img src="apps/windows/docs/panel.jpg" alt="The Dokey control panel on Windows" width="80%">
</div>

**Install.** Download `Dokey-<version>-Windows-Setup.exe` from [Releases](https://github.com/dhtoan/Dokey/releases/latest) and run it. One installer covers x86, x64 and ARM64, needs no administrator rights and no Visual C++ Redistributable. The installer is not code-signed yet, so SmartScreen may warn: choose **More info → Run anyway**.

- A **V/E** icon in the system tray. Switch with Ctrl+Shift, Alt+Z or a click on the icon.
- The same control panel as on macOS, drawn with GDI+ at each monitor's DPI.
- Steps aside while a Windows Chinese, Japanese or Korean IME is active. Starts a new word on a mouse click, a window change or an arrow key.
- Chrome/Edge address bar, Excel, Explorer: Dokey removes the selected autocomplete suggestion before it edits, so `ddoox` gives "đỗ", not "dđỗ".
- **Korean (2-beolsik):** choose it on the Typing page (“Kiểu gõ”) or in the tray menu; the Microsoft Korean IME is not needed.

**Updating.** Dokey checks for a new version and shows a Windows notification. Click it (or tray menu › **Update to Dokey X**, “Cập nhật lên Dokey X”) and choose **Update now**: Dokey downloads the installer, checks its SHA-256 and version, installs over the old copy and reopens. Turn this off on the Apps page (“Ứng dụng”) › **Check for updates automatically** (“Tự kiểm tra bản mới”).

**Uninstalling.** Settings › Apps › Dokey › Uninstall, or "Uninstall Dokey" in the Start menu.

Details: [apps/windows/README.md](apps/windows/README.md) (Vietnamese).

## Dokey 0.6: rewritten in Rust

Version 0.6 replaces all the C++ and Swift code with Rust. Typing behaviour is unchanged: the new engine answers every key the way the 0.5.4 engine did, except for the fixes listed below.

<div align="center">
<img src="docs/images/platforms.webp" alt="One Dokey Core engine written in Rust, shared by the macOS app and the Windows app" width="100%">
</div>

| | 0.5.4 | 0.6 |
|---|---|---|
| Typing engine | C++17 | Rust, no dependencies, `unsafe` forbidden by the compiler |
| Windows app | C++ Win32 | Rust calling Win32 directly (`windows-sys`) |
| macOS app | Swift + AppKit | Rust calling AppKit (`objc2`) |
| Build system | CMake, `swiftc`, `clang++` | One Cargo workspace |
| C API (`dokey.h`) | 10 functions | Unchanged, plus `dokey_version` |

### Bugs found and fixed

The rewrite came with a round of keyboard testing: every key was compared with the old C++ engine over 5.5 million random key sequences, and the Windows app was run inside a keyboard simulator. The bugs below are in the 0.5.4 design and are fixed in 0.6. Bugs 3 to 7 were found by the simulator and have not been reproduced on a real machine. Bugs 9 to 11 were found while comparing each Swift file with its Rust port; their fixes have not run on a Mac yet.

| # | Component | What 0.5.4 does | The fix in 0.6 |
|---|---|---|---|
| 1 | Engine | Backspace could rewrite letters that were not deleted: `twwo` shows "two", and ⌫ should leave "tw" but gave "tư" | Backspace returns an edit only when the remaining letters stay the same and just the tone mark moves. Otherwise the key goes through and Dokey starts a new word |
| 2 | Engine | Emoji and other characters outside the BMP were mangled in word breaks and in shortcut expansions | The engine works in code points and converts to UTF-16 only at the API boundary |
| 3 | Windows | A shortcut or Enter pressed right after a word was replayed with the Shift/Ctrl state at replay time, not at press time: Ctrl+S could become "s", Shift+Enter could become Enter | Modifier keys are queued in the same order as ordinary keys |
| 4 | Windows | Pressing Ctrl or Alt while Dokey was editing could turn Dokey's own Backspace into Ctrl+Backspace (delete a whole word) | Same as bug 3 |
| 5 | Windows | A Unicode character sent by another program (`VK_PACKET`) while Dokey was editing was replayed wrongly and lost | It is replayed as a Unicode character |
| 6 | Windows | With Delete as the autocomplete guard and Shift held, the system saw Shift+Delete (cut) | Dokey falls back to the `·` guard |
| 7 | Windows | Holding a key: if the first key-down passed and a later repeat was swallowed, the key-up was swallowed too and the system kept the key "down" | A key-up is swallowed only if no key-down passed |
| 8 | Windows updater | A release tag with unusual characters could reach the download file path; downloads had no size limit | Tags are limited to `A-Z a-z 0-9 . + _ -`; downloads are capped at 512 MiB and data beyond the announced size is refused |
| 9 | macOS updater | If the old app could not be moved aside, the swap script still went on to the command that deletes the installed app | The move is checked on its own; on failure the script stops and deletes nothing |
| 10 | macOS updater | A `.dmg` without a SHA-256 was checked against the digest of another file in the same release, so it was always refused | Each file uses only its own digest |
| 11 | macOS | The word counter was written by two threads at once; a damaged setting in `defaults` made the app stop abruptly | The counter is atomic; unknown values fall back to Telex / Unicode |
| 12 | Engine | The word "quốc" could not be typed with the spelling check on: `quoosc` stayed "quoosc", because the syllable table had no rhyme "ôc" after "qu" | 0.6.1: "quôc" is in the table. `quoos` and `quoon` still stay as typed |
| 13 | Engine | Names written with `k` before a, o, ô, ơ (Bắc Kạn, Mê Kông, Kơ Tu, Kà Tum), "Mnông", and the two rare rhymes "uêu" and "uyn" (nguều ngoào, màn tuyn) went back to the typed keys | 0.6.1: added to the syllable table (3,964 → 4,246 syllables). `kW` and clusters that English also uses, such as `hr`, `xt`, `pr`, `dr`, were not added, so `href`, `xterm`, `plus` and `drop` stay as typed |
| 14 | Engine | English words turned into strings that are not Vietnamese: `data` → "dât", `root` → "rôt", `keep` → "kêp", `OOP` → "ÔP" | 0.6.1: a syllable ending in c, ch, p or t is a word only with a sắc or nặng tone; without one, Dokey puts back the typed keys when the word ends. Final `k` (Đăk Hà) is not affected |

## Architecture

```mermaid
flowchart LR
    K([Key press]) --> T[Capture<br/>event tap / hook]
    T --> E[Dokey Core]
    E --> P[Parser<br/>Telex · VNI]
    P --> D{4,246 syllables}
    D -- valid --> R[Rebuild the word]
    D -- no --> W[Keep the typed keys]
    R --> S[Compare with the text on screen]
    W --> S
    S --> O([Delete N characters + insert new text])
```

The engine never touches the screen. It takes one character at a time and returns an edit: how many characters to delete and what to insert. The platform layer captures keys, asks the engine and applies the edit. The part of the Windows app that decides key order sits behind a trait, so it runs unchanged inside the keyboard simulator, without a real Windows session.

```
Dokey/
├── crates/
│   ├── dokey-core/     Engine: Telex, VNI, spelling, tone placement, shortcuts, Korean
│   ├── dokey-capi/     C API (dokey.h): static and dynamic library
│   └── dokey-cli/      The dokey-cli command-line tool
├── apps/
│   ├── windows/        Keyboard hook, GDI+ control panel, updater, Inno Setup installer
│   └── macos/          Event tap, AppKit control panel, updater, build.sh, install.sh
├── include/dokey/      dokey.h
├── docs/               Images, test results
├── site/               Website
└── .github/            CI, release pipeline, release notes
```

## Quality and testing

<div align="center">
<img src="docs/images/quality.webp" alt="Every change to Dokey goes through several layers of automated tests" width="100%">
</div>

For every change the CI pipeline runs `cargo fmt --check`, Clippy with warnings as errors, and the full test suite on Linux, macOS and Windows. `unsafe` code exists only where Dokey calls the operating system and in the C API, and every block carries a line that says why it is sound.

| Layer | What it checks | Size |
|---|---|---|
| Regression | Hand-written cases, 1,171 English and programming words that must stay as typed, 33 Vietnamese sentences in Telex | 1,405 checks |
| Round trip | All 4,246 syllables with every valid tone, in Telex and VNI, old tone style, capitals, tone key before the final consonant; a syllable ending in c, ch, p or t typed without its tone must go back to the typed keys | 179,686 checks |
| 0.5.4 golden corpus | 4,000 key sequences; the answer to every key must equal the C++ 0.5.4 engine's. 17 sequences changed on purpose in 0.6.1 (bugs 12 to 14) and are listed with their new hash in `golden_changed.txt` | 4,000 sequences |
| Differential fuzzing | Random key sequences run through the C++ 0.5.4 engine and the Rust engine side by side | 5.5 million sequences; 7,574 differ, all because of bug 1 above |
| Invariants | The engine always knows what is on screen; Backspace removes only the last character; emoji pass through intact | 20,000 random typing sessions |
| Korean | 2-beolsik syllable composition and the composer's invariants | 53,202 checks |
| Windows keyboard simulation | A virtual keyboard, a text box with autocomplete, and a delayed sender thread. The delayed result must equal the instant one | 18,000 delayed runs, 6,000 runs against the engine, 3,000 random event sequences |
| Mutation check | With modifier queueing switched off, 6 simulation tests must fail | 6/6 |
| Real typing on CI, Windows | `SendInput` into Notepad, a text box with autocomplete, and the real address bars of Chrome and Edge | `windows-app.yml` workflow |
| Real typing on CI, macOS | Opens TextEdit, posts keys at the HID level like a keyboard and reads the text back through Accessibility: Telex, VNI, capitals, Backspace, English words, English mode | 20 cases, `apps/macos/tests/typing-ci.sh`, `ci.yml` workflow |

### What has been verified

This table lists exactly what has run against the 0.6.0 code. The items marked "✅ CI" ran again and passed against the 0.6.1 code (the macOS control panel images were not compared by eye again); the new real typing test of 0.6.1 has its own row.

| Item | Status |
|---|---|
| Engine, C API, command-line tool: full test suite | ✅ Development machine (Windows 11 x64) and CI on Ubuntu, macOS 15, Windows Server 2022 |
| Windows app: x64 release build, 75 tests including the keyboard simulation | ✅ Windows 11 x64, development machine (GNU toolchain) |
| Windows control panel: 10 pages rendered to images and compared with 0.5.4 | ✅ 9 pages byte-identical; the About page differs in the version and the syllable count |
| Windows updater: reads the latest release on GitHub, downloads the installer, matches SHA-256 and version | ✅ Development machine (installer not run) |
| Compiles with Rust 1.85, the minimum supported version | ✅ Whole workspace, CI on Windows and macOS |
| MSVC builds for x86, x64, ARM64; tests on x64 and x86; `Dokey.exe --self-test` (hooks install and remove) | ✅ CI, Windows Server 2022 |
| Real typing with `SendInput`: Notepad, Chrome (text box, autocomplete, rich editor, address bar), the Edge address bar, Korean | ✅ CI, x64 build |
| Installer: silent install, relaunch of Dokey, clean uninstall | ✅ CI, x64 build |
| macOS app: type check and Clippy for `aarch64-apple-darwin` and `x86_64-apple-darwin`; tests of the logic (app classification, key delivery, preferences, updates) | ✅ Cross-compiled from Windows, development machine |
| macOS app: 109 tests of the logic, linking the Universal binary (x86_64 + arm64), packaging and ad-hoc signing `Dokey.app`, building the `.dmg`, `Dokey --self-test` (the arm64 build, and the Intel build under Rosetta) | ✅ CI, macOS 15 (Apple Silicon) |
| macOS control panel: built with AppKit and all 5 pages rendered to images, compared by eye with the Swift version | ✅ CI, macOS 15; layout and content match |
| macOS app, real typing: `apps/macos/tests/typing-ci.sh` runs `Dokey.app`, posts keys at the HID level into TextEdit and reads the text back; 20 cases (Telex, VNI, capitals, Backspace, English words, English mode), with the app built from source and with the `Dokey.app` inside the released `Dokey-0.6.1.dmg` | ✅ GitHub's CI machines: macOS 15 (Intel) |
| macOS app, real typing on Apple Silicon: one run with the app built from source passed 12 of 13 cases. The other case (capitals) failed because the test did not press the Shift key itself yet: the Intel machine failed in the same way, and passed 20/20 once the test was fixed | ⚠️ GitHub's CI machine, macOS 15 Apple Silicon. The fixed test has not run there yet because GitHub is short of arm64 machines; it is part of `ci.yml`, so later CI runs will run it |
| The released `Dokey-0.6.1.dmg`: SHA-256 matches, the bundle identifier and version are what the 0.5.4 updater requires, the ad-hoc signature verifies, Universal binary, `--self-test` | ✅ GitHub's CI machines, the same ones |
| macOS app: the menu bar item, the control panel used with a mouse, the Accessibility permission dialog, the update from 0.5.4 | ⚠️ Not checked by a person on a real Mac yet |
| The released `Dokey-0.6.1-Windows-Setup.exe`: SHA-256 matches, embedded version 0.6.1 (required by the 0.5.4 updater), silent install over the running app and relaunch | ✅ Development machine, Windows 11 x64 |
| 0.6.1 code (bugs 12 to 14): the real typing test `apps/windows/tests/typing-matrix.ps1`, which types with `SendInput` through 12 groups of typing styles (Telex, VNI, old tone style, spelling check off, Quick Telex, Esc, shortcuts, Korean, Ctrl+Shift, 33 sentences), 338 cases at 20 ms and 0 ms per key | ✅ Development machine, Windows 11 x64: 338/338 with the local build and with the `Dokey.exe` installed by the released 0.6.1 installer. This test is not part of CI |
| Daily hand typing with 0.6 on a real machine | ⚠️ Just started on one Windows machine; bug 12 was found this way |

Real-typing results for earlier versions on macOS: [docs/TESTING.md](docs/TESTING.md) (Vietnamese).

## Privacy and security

- **Keystrokes never leave your machine.** Dokey records no keystrokes, collects no data and has no server of its own.
- **The only network connection** is the check for, and download of, a new version from GitHub Releases over HTTPS. You can turn it off on the Apps page (“Ứng dụng”) › **Check for updates automatically** (“Tự kiểm tra bản mới”).
- **Updates are checked before they are installed:** the SHA-256 must match the release, and the version inside the file must be the one that was announced. The Windows installer is not code-signed yet, so trust currently rests on the HTTPS connection to GitHub.
- **The debug log is off by default** and stays on your machine when you turn it on (`~/Library/Logs/Dokey.log` on macOS, `%TEMP%\dokey-debug.log` on Windows). On Windows it records events and character counts only, never the keys you typed.
- **System permissions.** macOS requires the Accessibility permission for any input method of this kind. On Windows, Dokey runs with ordinary user rights and cannot type into windows that run as Administrator.

## For developers

```console
$ dokey-cli "Xin chaof cacs banj, Dokey gox tieengs Vieetj khoong nhayr chuwx."
Xin chào các bạn, Dokey gõ tiếng Việt không nhảy chữ.
```

<details>
<summary><b>Build from source</b></summary>

You need Rust 1.85 or newer. On Windows, releases are built with the MSVC toolchain (Visual Studio Build Tools 2022). On macOS you need the Command Line Tools.

```bash
# Engine, C API and command-line tool
cargo test -p dokey-core -p dokey-capi -p dokey-cli
cargo build --release -p dokey-cli

# Windows app -> target/release/Dokey.exe
cargo test -p dokey-windows
cargo build --release -p dokey-windows

# macOS app -> apps/macos/build/Dokey.app and Dokey-<version>.dmg
apps/macos/build.sh --dmg
```

</details>

<details>
<summary><b>Command-line tool</b></summary>

```bash
dokey-cli "Vieetj Nam"                 # Việt Nam
echo "chaof buooir sangs" | dokey-cli  # chào buổi sáng
dokey-cli --vni "Vie65t Nam"           # Việt Nam
dokey-cli --old-tone "hoaf binhf"      # hòa bình
dokey-cli --korean "gksrnr"            # 한국
```

</details>

<details>
<summary><b>Using the engine from Rust</b></summary>

```rust
use dokey_core::{Engine, Options};

assert_eq!(Engine::simulate("tieengs Vieetj ", &Options::default()), "tiếng Việt ");

let mut engine = Engine::new(Options::default());
assert!(!engine.key('a').handled);       // "a" passes through
let edit = engine.key('a');              // "aa" -> "â"
assert_eq!((edit.backspaces, edit.insert.as_str()), (1, "â"));
```

</details>

<details>
<summary><b>Using the engine through the C API</b></summary>

The `dokey-core-<version>-<platform>` packages on the Releases page contain `dokey-cli`, the static library, the dynamic library and `dokey.h`.

```c
#include <dokey/dokey.h>

dokey_options opt = { DOKEY_TELEX, DOKEY_UNICODE, /*modern*/ 1, /*spell*/ 1, /*quick telex*/ 0 };
dokey_engine* engine = dokey_create(&opt);

dokey_edit edit;
if (dokey_key(engine, typedChar, &edit)) {
    // Swallow the key, delete edit.backspaces characters, insert edit.text (UTF-16).
} else {
    // Let the original key through.
}
dokey_reset(engine);      // on a mouse click, an app switch, an arrow key
dokey_destroy(engine);
```

</details>

Engine behaviour specification: [SPEC.md](SPEC.md) (Vietnamese).

## FAQ

<details>
<summary><b>What is a good Vietnamese keyboard for Mac?</b></summary>

Dokey is a free Vietnamese input method for macOS 10.13 and later, on both Intel and Apple Silicon. It supports Telex and VNI, checks spelling, keeps English words as typed, and is designed not to scramble text in Chrome, Edge, Safari, ChatGPT, Claude, Notion and VS Code.

</details>

<details>
<summary><b>Why do characters jump when I type Vietnamese in Chrome?</b></summary>

Chrome and Electron apps handle keys in a separate process, so the delete keys and the new text can arrive out of order or be dropped. Dokey injects the correction right where the key is captured, selects the old text and types over it in one step, and never reuses the key code of a key you are holding.

</details>

<details>
<summary><b>Letters go missing in ChatGPT or Claude (Hãy becomes Hy)?</b></summary>

This is a common problem with ProseMirror-style editors. Dokey fixed it in 0.3.2: install Dokey, grant Accessibility, and typing works normally.

</details>

<details>
<summary><b>Is Dokey free? Does it use Unikey or OpenKey code?</b></summary>

Dokey is free for personal use, with no ads and no paid tier. It is written entirely from scratch around its own engine, Dokey Core (Rust), and contains no code from any other input method.

</details>

<details>
<summary><b>Installed on a Mac, but no accents appear?</b></summary>

Dokey needs the **Accessibility** permission. Open **System Settings › Privacy & Security › Accessibility**, remove Dokey (−), add `/Applications/Dokey.app` again (+) and turn the switch on. You have to repeat this after every update. The control panel has an **Accessibility permission** card (“Quyền Trợ năng”) that shows whether Dokey is ready.

</details>

<details>
<summary><b>No accents in password fields or in Terminal with "Secure Keyboard Entry"?</b></summary>

When an app turns on Secure Input (password fields, Terminal's Secure Keyboard Entry option), macOS stops every input method from reading keys. This is an operating-system security feature.

</details>

<details>
<summary><b>Fast typing on an old machine still goes wrong now and then?</b></summary>

Open the control panel, go to **Apps** (“Ứng dụng”) and turn on **Slow machine compatibility** (“Tương thích máy chậm”). If the problem remains, report it in [Issues](https://github.com/dhtoan/Dokey/issues) with the app's name and the keys you typed (for example `Haxy` → `Hy`).

</details>

<details>
<summary><b>How do I turn Vietnamese off for one app?</b></summary>

Keep **Remember the mode per app** (“Nhớ chế độ theo ứng dụng”) on (the default), open that app and press the switch key (⌃⇧ on Mac, Ctrl+Shift on Windows) to go to English. The next time you open the app it starts in English.

</details>

## Roadmap

| Version | Contents | Status |
|---|---|---|
| **0.1** | Dokey Core: Telex, VNI, spell checking, C API, command-line tool | ✅ |
| **0.2** | macOS app (Intel and Apple Silicon) | ✅ |
| **0.3** | Windows app; fix for lost letters in Claude and browsers; new control panel | ✅ |
| **0.4** | Text shortcuts, Quick Telex, undo with Esc, reopening a word, app exclusions, Google Docs, Spotlight | ✅ |
| **0.5** | Experimental Korean 2-beolsik, self-update on macOS and Windows, address-bar fixes | ✅ |
| **0.6** | Full rewrite in Rust; keyboard simulator; the 11 fixes above | 🚧 Waiting for CI and real-machine typing |
| After 0.6 | Encoding converter; TCVN3, VNI Windows and CP1258 encodings | 🗓️ |
| 1.0 | Code signing and notarization, official release | 🗓️ |

Changes in each version: [Releases](https://github.com/dhtoan/Dokey/releases).

## Support Dokey

Dokey is **free** for personal use and always will be: no ads, no data collection, no paid tier.

One thing Dokey can't do alone yet is **Apple code signing**. An Apple Developer account costs **99 USD a year**. With it:

- ✅ Open the `.dmg` and install, **no "unidentified developer" warning**, no Terminal command.
- ✅ **No need to grant Accessibility again after every update**: a stable signature means macOS remembers the permission.
- ✅ One-click updates for everyone, no GitHub CLI needed.
- ✅ A path to a Mac App Store version of Dokey.

![Apple Developer fund 2026](https://img.shields.io/badge/Apple_Developer_fund_2026-0_%2F_99_USD-F59E0B)

If Dokey makes your Vietnamese typing a little nicer every day, buy the author a coffee. Every contribution goes to the goal above. Anything left over goes to a Windows code-signing certificate, so the installer no longer triggers SmartScreen warnings.

<table>
<tr>
<td align="center" width="50%">
<img src="https://img.vietqr.io/image/TCB-6868686139-compact.svg?addInfo=dokey&accountName=App+Dokey" alt="Techcombank VietQR code to support Dokey" width="220"><br>
<b>Bank transfer</b><br>
Scan with any Vietnamese banking app<br>
Techcombank · App Dokey · note <code>dokey</code>
</td>
<td align="center" width="50%">
<img src="docs/images/sponsor/momo.png" alt="MoMo QR code to support Dokey" width="220"><br>
<b>MoMo wallet</b><br>
Scan with MoMo or a banking app<br>
Add the note <code>dokey</code>
</td>
</tr>
</table>

| | |
|---|---|
| 🧋 20,000 ₫ | An iced tea for the person who writes your input method |
| ☕ 50,000 ₫ | A Vietnamese iced coffee, enough to fix one typing bug |
| 🍜 100,000 ₫ | A bowl of phở, enough for a new feature |
| 🍎 99 USD | A whole year of Apple signing for everyone |

Want your name in **Supporters** below? Add it to the transfer note (for example `dokey Minh Anh`). Otherwise you stay anonymous. International options (GitHub Sponsors, Ko-fi) are coming soon.

**Can't sponsor right now?** No problem at all. A ⭐ on the repo, telling a friend, or reporting a typing bug is support too.

### 💛 Supporters

*No one yet. Be the first!*

## Paper

Dokey's design and test results are described in a working paper. The paper covers the C++ implementation before 0.6; the model of rebuilding the whole word after every key is the same in the Rust version.

> Do Huy Toan (2026). *Dokey: A Vietnamese Input Method That Rebuilds the Whole Word on Every Keystroke* (Version 2) [Working paper]. Zenodo. https://doi.org/10.5281/zenodo.23888629

PDF: [dhtoan.github.io/papers/dokey-2026](https://dhtoan.github.io/papers/dokey-2026/) · [Zenodo](https://zenodo.org/records/23888629)

## License

Dokey is **proprietary software**. © 2026 Do Huy Toan ([dhtoan](https://github.com/dhtoan)). All rights reserved.

You may install and use official releases for your own use. Copying, modifying, redistributing, decompiling or using the source code to build another product is **prohibited** without the author's written permission. Full text: [LICENSE](LICENSE).

Dokey is written entirely from scratch and contains no code from any other input method.

---

<div align="center">

© 2026 Do Huy Toan (dhtoan). All rights reserved.

</div>
