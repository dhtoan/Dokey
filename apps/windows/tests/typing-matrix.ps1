# Dokey for Windows - typing matrix: every typing mode through the real keyboard path.
# Copyright (c) 2026 Do Huy Toan. All rights reserved.
#
# Starts Dokey with its own registry key (DOKEY_REGISTRY_KEY, so the settings of
# an installed Dokey are left alone) and a small window with one text box, types
# with SendInput like a physical keyboard, and compares the text box with what
# is expected: written by hand, taken from the corpus, or asked from dokey-cli,
# which runs the same engine without any keyboard.
#
#   typing-matrix.ps1 -Exe path\Dokey.exe [-Cli path\dokey-cli.exe] [-Corpus vietnamese_telex.txt]
#                     [-Delays 20,0] [-CloseRunning]
#
# -CloseRunning asks a Dokey that is already running to quit, and starts it
# again when the test is over. Do not touch the keyboard or mouse while it runs.
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [string]$Cli = '',
    [string]$Corpus = '',
    [int[]]$Delays = @(20, 0),
    [switch]$CloseRunning,
    [string]$RegistryKey = 'Software\Dokey-typing-test'
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8

Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class DokeyT {
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("user32.dll")] static extern bool BringWindowToTop(IntPtr h);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool AttachThreadInput(uint a, uint b, bool attach);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    [StructLayout(LayoutKind.Sequential)] struct RECT { public int left; public int top; public int right; public int bottom; }
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string c, string w);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string w);
    // PowerShell passes $null to a string parameter as "", which FindWindow
    // reads as "a window with an empty title": the nulls are given here.
    public static IntPtr DokeyWindow() { return FindWindow("DokeyMainWindow", null); }
    public static IntPtr WindowTitled(string title) { return FindWindow(null, title); }
    public static IntPtr FirstChild(IntPtr parent) { return FindWindowEx(parent, IntPtr.Zero, null, null); }
    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "SendMessageW")] static extern IntPtr SendText(IntPtr h, int m, IntPtr w, StringBuilder l);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "SendMessageW")] static extern IntPtr SendString(IntPtr h, int m, IntPtr w, string l);
    [DllImport("user32.dll", EntryPoint = "SendMessageW")] static extern IntPtr Send(IntPtr h, int m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, int m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern short VkKeyScan(char c);
    [DllImport("user32.dll")] static extern uint MapVirtualKey(uint code, uint type);
    [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint n, INPUT[] inputs, int size);
    [StructLayout(LayoutKind.Sequential)] struct KEYBDINPUT { public ushort wVk; public ushort wScan; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Sequential)] struct MOUSEINPUT { public int dx; public int dy; public uint mouseData; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Explicit)] struct UNION { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; }
    [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type; public UNION u; }

    public static void Key(ushort vk, bool up) {
        INPUT[] i = new INPUT[1];
        i[0].type = 1;
        i[0].u.ki.wVk = vk;
        i[0].u.ki.wScan = (ushort)MapVirtualKey(vk, 0);
        // Arrows, Home, End, Insert, Delete are extended keys.
        bool extended = (vk >= 0x21 && vk <= 0x28) || vk == 0x2D || vk == 0x2E;
        i[0].u.ki.dwFlags = (up ? 2u : 0u) | (extended ? 1u : 0u);
        SendInput(1, i, Marshal.SizeOf(typeof(INPUT)));
    }
    public static void Press(ushort vk) { Key(vk, false); Key(vk, true); }
    // A key pressed with a modifier held, e.g. Ctrl+A.
    public static void Chord(ushort modifier, ushort vk) {
        Key(modifier, false); Key(vk, false); Key(vk, true); Key(modifier, true);
    }
    // Ctrl+Shift, Dokey's default switch between Vietnamese and English.
    public static void CtrlShift() {
        Key(0x11, false); Key(0x10, false); Key(0x10, true); Key(0x11, true);
    }
    // Types `text` one key press at a time, `delayMs` apart.
    // '\n' is Enter, '\b' Backspace, '\t' Tab, '\x1b' Esc.
    public static void Type(string text, int delayMs) {
        foreach (char c in text) {
            ushort vk; bool shift = false;
            if (c == '\n') vk = 0x0D; else if (c == '\b') vk = 0x08; else if (c == '\t') vk = 0x09; else if (c == '\x1b') vk = 0x1B;
            else { short s = VkKeyScan(c); vk = (ushort)(s & 0xFF); shift = (s & 0x100) != 0; }
            if (shift) Key(0x10, false);
            Key(vk, false);
            Key(vk, true);
            if (shift) Key(0x10, true);
            if (delayMs > 0) Thread.Sleep(delayMs);
        }
    }
    // Lowercase letters and spaces with rollover: each key goes down before
    // the previous one comes up, as in fast real typing.
    public static void TypeRolled(string text, int delayMs) {
        ushort last = 0;
        foreach (char c in text) {
            ushort vk = (ushort)(VkKeyScan(c) & 0xFF);
            Key(vk, false);
            if (last != 0) Key(last, true);
            last = vk;
            if (delayMs > 0) Thread.Sleep(delayMs);
        }
        if (last != 0) Key(last, true);
    }
    public static string Text(IntPtr edit) {
        int length = (int)Send(edit, 0x000E, IntPtr.Zero, IntPtr.Zero);
        StringBuilder text = new StringBuilder(length + 1);
        SendText(edit, 0x000D, (IntPtr)(length + 1), text);
        return text.ToString();
    }
    public static void Clear(IntPtr edit) { SendString(edit, 0x000C, IntPtr.Zero, ""); }
    // Brings `h` to the front. Windows may refuse a plain SetForegroundWindow
    // from a process that is not in front itself.
    public static bool Focus(IntPtr h) {
        if (GetForegroundWindow() == h) return true;
        SetForegroundWindow(h);
        Thread.Sleep(80);
        if (GetForegroundWindow() == h) return true;
        uint pid;
        uint front = GetWindowThreadProcessId(GetForegroundWindow(), out pid);
        uint me = GetCurrentThreadId();
        AttachThreadInput(me, front, true);
        BringWindowToTop(h);
        SetForegroundWindow(h);
        AttachThreadInput(me, front, false);
        Thread.Sleep(120);
        if (GetForegroundWindow() == h) return true;
        // A process that sent the last input may set the foreground window:
        // an Alt press is the usual way to become that process.
        Press(0x12);
        SetForegroundWindow(h);
        Thread.Sleep(150);
        if (GetForegroundWindow() == h) return true;
        // Last resort: click inside the window, as a person would.
        RECT r;
        if (!GetWindowRect(h, out r)) return false;
        SetCursorPos((r.left + r.right) / 2, (r.top + r.bottom) / 2 + 20);
        INPUT[] click = new INPUT[2];
        click[0].type = 0; click[0].u.mi.dwFlags = 0x0002;
        click[1].type = 0; click[1].u.mi.dwFlags = 0x0004;
        SendInput(2, click, Marshal.SizeOf(typeof(INPUT)));
        Thread.Sleep(250);
        return GetForegroundWindow() == h;
    }
}
'@

# ---- the window that is typed into ---------------------------------------------------

$title = "Dokey typing test $PID"
$hostScript = Join-Path $env:TEMP "dokey-typing-host-$PID.ps1"
Set-Content -Path $hostScript -Encoding UTF8 -Value @"
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
`$form = New-Object System.Windows.Forms.Form
`$form.Text = '$title'
`$form.Width = 760
`$form.Height = 260
`$form.TopMost = `$true
`$form.StartPosition = 'CenterScreen'
`$box = New-Object System.Windows.Forms.TextBox
`$box.Multiline = `$true
`$box.AcceptsReturn = `$true
`$box.AcceptsTab = `$true
`$box.Dock = 'Fill'
`$box.Font = New-Object System.Drawing.Font('Segoe UI', 13)
`$form.Controls.Add(`$box)
# A multiline TextBox has no Ctrl+A of its own here.
`$box.Add_KeyDown({ param(`$sender, `$e) if (`$e.Control -and `$e.KeyCode -eq 'A') { `$box.SelectAll(); `$e.SuppressKeyPress = `$true } })
`$form.Add_Shown({ `$form.Activate(); `$box.Focus() })
[System.Windows.Forms.Application]::Run(`$form)
"@

$script:hwnd = [IntPtr]::Zero
$script:edit = [IntPtr]::Zero
$script:dokey = $null
$script:failures = New-Object System.Collections.ArrayList
$script:passed = 0
$script:skipped = 0

function Start-TestDokey([hashtable]$values) {
    $path = "HKCU:\$RegistryKey"
    if (Test-Path $path) { Remove-Item -Path $path -Recurse -Force }
    New-Item -Path $path -Force | Out-Null
    $all = @{
        Vietnamese = 1; Method = 0; CheckSpelling = 1; ModernTone = 1; Hotkey = 0; Language = 0
        QuickTelex = 0; EscUndo = 0; MacrosEnabled = 0; AutoCheckUpdates = 0
    }
    foreach ($name in $values.Keys) { $all[$name] = $values[$name] }
    foreach ($name in $all.Keys) {
        if ($all[$name] -is [string]) {
            Set-ItemProperty -Path $path -Name $name -Value $all[$name] -Type String
        } else {
            Set-ItemProperty -Path $path -Name $name -Value ([int]$all[$name]) -Type DWord
        }
    }
    $env:DOKEY_REGISTRY_KEY = $RegistryKey
    $script:dokey = Start-Process -FilePath $Exe -ArgumentList '--background' -PassThru
    Remove-Item Env:\DOKEY_REGISTRY_KEY
    foreach ($i in 1..50) {
        if ([DokeyT]::DokeyWindow() -ne [IntPtr]::Zero) { break }
        Start-Sleep -Milliseconds 100
    }
    if ([DokeyT]::DokeyWindow() -eq [IntPtr]::Zero) { throw "Dokey did not start: $Exe" }
    Start-Sleep -Milliseconds 400
}

# Asks Dokey to quit, so that it removes its hooks and tray icon itself.
function Stop-TestDokey {
    if (-not $script:dokey) { return }
    $window = [DokeyT]::DokeyWindow()
    if ($window -ne [IntPtr]::Zero) { [DokeyT]::PostMessage($window, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
    if (-not $script:dokey.WaitForExit(4000)) { Stop-Process -Id $script:dokey.Id -Force -ErrorAction SilentlyContinue }
    $script:dokey = $null
    Start-Sleep -Milliseconds 300
}

# What the engine alone answers for `keys` (one line), or $null without dokey-cli.
function Get-Oracle([string[]]$flags, [string]$keys) {
    if (-not $Cli) { return $null }
    $out = $keys | & $Cli @flags
    return ($out -join "`n")
}

function Format-Text([string]$text) {
    return '"' + $text.Replace("`r", '\r').Replace("`n", '\n').Replace("`t", '\t').Replace([string][char]8, '\b').Replace([string][char]27, '\e') + '"'
}

# Types into the emptied text box and returns its text once it stops changing.
function Invoke-Typing([scriptblock]$typing) {
    if (-not [DokeyT]::Focus($script:hwnd)) { throw 'The test window is not in front and cannot be brought there.' }
    [DokeyT]::Press(0x23)     # End: Dokey forgets the word of the previous case
    Start-Sleep -Milliseconds 80
    [DokeyT]::Clear($script:edit)
    & $typing
    $last = $null
    $stable = 0
    foreach ($i in 1..80) {
        Start-Sleep -Milliseconds 50
        $now = [DokeyT]::Text($script:edit)
        if ([string]::Equals($now, $last, [StringComparison]::Ordinal)) { $stable++ } else { $stable = 0; $last = $now }
        if ($stable -ge 6) { break }
    }
    return @{ text = $last; focused = ([DokeyT]::GetForegroundWindow() -eq $script:hwnd) }
}

function Test-Case([string]$group, [string]$name, [string]$shown, [string]$want, [scriptblock]$typing) {
    $result = Invoke-Typing $typing
    if (-not $result.focused) {
        # Something else came to the front: the keys may have gone there. Once more.
        Start-Sleep -Milliseconds 500
        $result = Invoke-Typing $typing
    }
    if ([string]::Equals($result.text, $want, [StringComparison]::Ordinal)) {
        $script:passed++
        return
    }
    $note = ''
    if (-not $result.focused) { $note = ' (the window lost the focus)' }
    [void]$script:failures.Add("[$group] $name$note`n    keys: $shown`n    want: $(Format-Text $want)`n    got:  $(Format-Text $result.text)")
    Write-Host "FAIL [$group] $name$note"
    Write-Host "    keys: $shown"
    Write-Host "    want: $(Format-Text $want)"
    Write-Host "    got:  $(Format-Text $result.text)"
}

# One group: Dokey with `settings`, then every case at every delay.
#   @{ keys = '...'; want = '...' }   typed text and the expected result
#   @{ keys = '...' }                 the result is asked from dokey-cli (`flags`)
#   @{ name = '...'; want = '...'; run = { param($delay) ... } }   anything else
function Invoke-Group([string]$group, [hashtable]$settings, [string[]]$flags, [object[]]$cases, [bool]$english = $false) {
    Write-Host "== $group"
    Start-TestDokey $settings
    try {
        foreach ($case in $cases) {
            if ($case.run) {
                foreach ($delay in $Delays) {
                    $run = $case.run
                    Test-Case $group "$($case.name), $delay ms" $case.name $case.want ({ & $run $delay }.GetNewClosure())
                }
                continue
            }
            $keys = [string]$case.keys
            $want = $case.want
            $plain = $keys -notmatch '[\b\t\x1b\n]'
            if (-not $english -and $plain) {
                $oracle = Get-Oracle $flags $keys
                if ($null -eq $want) { $want = $oracle }
                elseif ($null -ne $oracle -and -not [string]::Equals($oracle, $want, [StringComparison]::Ordinal)) {
                    [void]$script:failures.Add("[$group] the engine disagrees with the expected text`n    keys: $(Format-Text $keys)`n    want: $(Format-Text $want)`n    cli:  $(Format-Text $oracle)")
                    Write-Host "FAIL [$group] dokey-cli gives $(Format-Text $oracle) for $(Format-Text $keys), expected $(Format-Text $want)"
                }
            }
            if ($null -eq $want) { $script:skipped++; continue }
            if ($plain) {
                # End the last word, as dokey-cli does at the end of a line: a word
                # that is not Vietnamese goes back to its keys only then (aw -> ă -> "aw ").
                $keys += ' '
                $want += ' '
            }
            foreach ($delay in $Delays) {
                Test-Case $group "typed, $delay ms" (Format-Text $keys) $want ({ [DokeyT]::Type($keys, $delay) }.GetNewClosure())
            }
            if ($plain -and $keys -cmatch '^[a-z ]+$') {
                foreach ($delay in @(8, 0)) {
                    Test-Case $group "rolled, $delay ms" (Format-Text $keys) $want ({ [DokeyT]::TypeRolled($keys, $delay) }.GetNewClosure())
                }
            }
        }
    } finally {
        Stop-TestDokey
    }
}

# ---- cases ---------------------------------------------------------------------------

$esc = [string][char]27
$bs = [string][char]8

# Shortcuts pressed right after a word: the keys must keep their meaning.
$shortcuts = @(
    @{ name = 'word, Ctrl+A, x'; want = 'x'; run = { param($d) [DokeyT]::Type('dduowngf', $d); [DokeyT]::Chord(0x11, 0x41); [DokeyT]::Type('x', $d) } },
    @{ name = 'words, Shift+Home, x'; want = 'x'; run = { param($d) [DokeyT]::Type('xin chaof', $d); [DokeyT]::Chord(0x10, 0x24); [DokeyT]::Type('x', $d) } },
    @{ name = 'word, Home, x'; want = 'xnam'; run = { param($d) [DokeyT]::Type('nam', $d); [DokeyT]::Press(0x24); [DokeyT]::Type('x', $d) } },
    @{ name = 'word, Left, Delete'; want = 'na'; run = { param($d) [DokeyT]::Type('nam', $d); [DokeyT]::Press(0x25); [DokeyT]::Press(0x2E) } }
)

$telex = @(
    @{ keys = 'Vieetj Nam'; want = 'Việt Nam' },
    @{ keys = 'dduowngf'; want = 'đường' },
    @{ keys = 'DDuowngf'; want = 'Đường' },
    @{ keys = 'DDUOWNGF'; want = 'ĐƯỜNG' },
    @{ keys = 'VIEETJ NAM'; want = 'VIỆT NAM' },
    @{ keys = 'tieengs vieetj'; want = 'tiếng việt' },
    @{ keys = 'nguowif'; want = 'người' },
    @{ keys = 'nguwowif'; want = 'người' },
    @{ keys = 'truwowngf hocj'; want = 'trường học' },
    @{ keys = 'quyeets ddinhj'; want = 'quyết định' },
    @{ keys = 'giuwax'; want = 'giữa' },
    @{ keys = 'khoong cos gif'; want = 'không có gì' },
    @{ keys = 'hoaf thuyr khoer'; want = 'hoà thuỷ khoẻ' },
    @{ keys = 'nghieeng nghieengx'; want = 'nghiêng nghiễng' },
    @{ keys = 'uwowng uwowngs'; want = 'ương ướng' },
    @{ keys = 'chuyeenr khuyur'; want = 'chuyển khuỷu' },
    @{ keys = 'xin chaof, banj! khoer khoong?'; want = 'xin chào, bạn! khoẻ không?' },
    @{ keys = 'toor quoosc, quoocs gia'; want = 'tổ quốc, quốc gia' },
    @{ keys = 'Bawcs Kanj, Mee Koong, Kow Tu'; want = 'Bắc Kạn, Mê Kông, Kơ Tu' },
    @{ keys = 'href kW plus xterm drop'; want = 'href kW plus xterm drop' },
    @{ keys = 'data root keep meet boot'; want = 'data root keep meet boot' },
    @{ keys = "nuowc ${bs}s"; want = 'nước' },
    @{ keys = 'windows chrome google'; want = 'windows chrome google' },
    @{ keys = 'user password text'; want = 'user password text' },
    @{ keys = 'nam 2024, 50% a1 b2 (c3)'; want = 'nam 2024, 50% a1 b2 (c3)' },
    @{ keys = 'aaa ooo eee ddd' },
    @{ keys = 'ass aff arr axx ajj' },
    @{ keys = 'w uw ow aw' },
    @{ keys = 'twwo' ; want = 'two' },
    @{ keys = 'thoong tin vaf truyeenf thoong' },
    @{ keys = 'Nguyeenx Vawn An, Traanf Thij Bichs' },
    @{ keys = 'dduwowcj dduowcj dwowcj' },
    @{ keys = 'gias gif gix quas quar' },
    @{ keys = 'email@dokey.vn http://example.com/a?b=1' },
    @{ keys = "vieetj`nnam"; want = "việt`r`nnam" },
    @{ keys = "vieetj`tnam"; want = "việt`tnam" },
    @{ keys = "toois$bs"; want = 'tố' },
    @{ keys = "hoanf$bs"; want = 'hoà' },
    @{ keys = "xin ${bs}f"; want = 'xìn' },
    @{ keys = "twwo$bs"; want = 'tw' },
    @{ keys = "vieetj$bs$bs${bs}eetj"; want = 'vệt' },
    @{ keys = "vieetj$bs$bs${bs}ieetj"; want = 'việt' },
    @{ keys = "nguowif$bs$bs$bs$bs$bs${bs}nam"; want = 'nam' },
    @{ keys = "tieengs$esc"; want = 'tiếng' }
) + $shortcuts

$telexOldTone = @(
    @{ keys = 'hoaf thuyr khoer'; want = 'hòa thủy khỏe' },
    @{ keys = 'hoanf toanf thuyeenf'; want = 'hoàn toàn thuyền' },
    @{ keys = "hoanf$bs"; want = 'hòa' },
    @{ keys = 'quas quys giaf'; want = 'quá quý già' }
)

$telexNoSpell = @(
    @{ keys = 'windows text user ruf' },
    @{ keys = 'Vieetj Nam dduowngf'; want = 'Việt Nam đường' }
)

$quickTelex = @(
    @{ keys = 'cca nnhe ggi kkong ttu'; want = 'cha nghe gii khong thu' },
    @{ keys = 'ccaof kkoong pphair' },
    @{ keys = 'Vieetj Nam'; want = 'Việt Nam' }
)

$escUndo = @(
    @{ keys = "tieengs$esc"; want = 'tieengs' },
    @{ keys = "dduowngf$esc ddi"; want = 'dduowngf đi' },
    @{ keys = "Vieetj$esc"; want = 'Vieetj' }
)

$macros = @(
    @{ keys = 'vn '; want = 'Việt Nam ' },
    @{ keys = 'VN '; want = 'VIỆT NAM ' },
    @{ keys = 'ko cos gif'; want = 'không có gì' },
    @{ keys = 'btw, vn.'; want = 'by the way, Việt Nam.' },
    @{ keys = 'smile '; want = 'cười 😀 ' },
    @{ keys = 'vnn '; want = 'vnn ' }
)

$vni = @(
    @{ keys = 'Vie65t Nam'; want = 'Việt Nam' },
    @{ keys = 'd9u7o7ng2'; want = 'đường' },
    @{ keys = 'D9u7o7ng2'; want = 'Đường' },
    @{ keys = 'ngu7o7i2'; want = 'người' },
    @{ keys = 'to6i ye6u tie61ng Vie65t'; want = 'tôi yêu tiếng Việt' },
    @{ keys = 'kho6ng co1 gi2'; want = 'không có gì' },
    @{ keys = 'hoa2 thuy3 khoe3'; want = 'hoà thuỷ khoẻ' },
    @{ keys = 'a8n na8m ma81t'; want = 'ăn năm mắt' },
    @{ keys = 'nam 2024 so61 10'; want = 'nam 2024 số 10' },
    @{ keys = 'quo61c te61, Ba81c Ka5n'; want = 'quốc tế, Bắc Kạn' },
    @{ keys = 'windows 11 chrome' },
    @{ keys = 'a11 o66 d99' },
    @{ keys = "tie61ng$bs"; want = 'tiến' },
    @{ keys = "hoan2$bs"; want = 'hoà' }
) + $shortcuts

$vniOldTone = @(
    @{ keys = 'hoa2 thuy3 khoe3'; want = 'hòa thủy khỏe' },
    @{ keys = "hoan2$bs"; want = 'hòa' }
)

$korean = @(
    @{ keys = 'dkssudgktpdy gksrnr'; want = '안녕하세요 한국' },
    @{ keys = 'gksrmf'; want = '한글' },
    @{ keys = 'rkskek fkakqk'; want = '가나다 라마바' },
    @{ keys = 'Rhc Tkfka'; want = '꽃 싸람' },
    @{ keys = "gksrnr$bs"; want = '한구' },
    @{ keys = 'dhl dnjf dml'; want = '외 월 의' }
)

$englishMode = @(
    @{ keys = 'Vieetj Nam dduowngf'; want = 'Vieetj Nam dduowngf' },
    @{ keys = 'aaa www ass'; want = 'aaa www ass' }
) + $shortcuts

$switching = @(
    @{ name = 'Ctrl+Shift switches to English and back'; want = 'việt vieetj việt';
       run = { param($d) [DokeyT]::Type('vieetj ', $d); [DokeyT]::CtrlShift(); Start-Sleep -Milliseconds 150; [DokeyT]::Type('vieetj ', $d); [DokeyT]::CtrlShift(); Start-Sleep -Milliseconds 150; [DokeyT]::Type('vieetj', $d) } }
)

$sentences = @()
if ($Corpus) {
    foreach ($line in [IO.File]::ReadAllLines($Corpus, [Text.Encoding]::UTF8)) {
        if ($line.StartsWith('#') -or -not $line.Contains(' | ')) { continue }
        $parts = $line -split ' \| ', 2
        $sentences += @{ keys = $parts[0]; want = $parts[1] }
    }
}

# ---- run -----------------------------------------------------------------------------

$restart = $null
$running = @(Get-Process -Name Dokey -ErrorAction SilentlyContinue)
if ($running.Count -gt 0) {
    if (-not $CloseRunning) { throw 'Dokey is running. Quit it first, or pass -CloseRunning.' }
    $restart = $running[0].Path
    $window = [DokeyT]::DokeyWindow()
    if ($window -ne [IntPtr]::Zero) { [DokeyT]::PostMessage($window, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
    foreach ($i in 1..50) {
        if (@(Get-Process -Name Dokey -ErrorAction SilentlyContinue).Count -eq 0) { break }
        Start-Sleep -Milliseconds 100
    }
    if (@(Get-Process -Name Dokey -ErrorAction SilentlyContinue).Count -gt 0) { throw 'The running Dokey did not quit.' }
    Write-Host "Closed the running Dokey ($restart); it is started again at the end."
}

$window = Start-Process -FilePath powershell.exe -ArgumentList '-NoProfile', '-STA', '-ExecutionPolicy', 'Bypass', '-WindowStyle', 'Hidden', '-File', "`"$hostScript`"" -PassThru
try {
    foreach ($i in 1..100) {
        $script:hwnd = [DokeyT]::WindowTitled($title)
        if ($script:hwnd -ne [IntPtr]::Zero) { break }
        Start-Sleep -Milliseconds 100
    }
    if ($script:hwnd -eq [IntPtr]::Zero) { throw 'The test window did not open.' }
    # The window can be found a moment before its text box exists.
    foreach ($i in 1..50) {
        $script:edit = [DokeyT]::FirstChild($script:hwnd)
        if ($script:edit -ne [IntPtr]::Zero) { break }
        Start-Sleep -Milliseconds 100
    }
    if ($script:edit -eq [IntPtr]::Zero) { throw 'The text box was not found.' }
    Start-Sleep -Milliseconds 500

    $macroList = "vn = Việt Nam`nko = không`nbtw = by the way`nsmile = cười 😀`n"
    Invoke-Group 'English mode (control)' @{ Vietnamese = 0 } @() $englishMode $true
    Invoke-Group 'Telex' @{} @() $telex
    Invoke-Group 'Telex, old tone style' @{ ModernTone = 0 } @('--old-tone') $telexOldTone
    Invoke-Group 'Telex, spell check off' @{ CheckSpelling = 0 } @('--no-spell') $telexNoSpell
    Invoke-Group 'Telex, Quick Telex' @{ QuickTelex = 1 } @('--quick-telex') $quickTelex
    Invoke-Group 'Telex, Esc undo' @{ EscUndo = 1 } @() $escUndo
    Invoke-Group 'Telex, shortcuts (macros)' @{ MacrosEnabled = 1; Macros = $macroList } @() $macros $true
    Invoke-Group 'VNI' @{ Method = 1 } @('--vni') $vni
    Invoke-Group 'VNI, old tone style' @{ Method = 1; ModernTone = 0 } @('--vni', '--old-tone') $vniOldTone
    Invoke-Group 'Korean 2-beolsik' @{ Language = 1 } @('--korean') $korean
    Invoke-Group 'Switching with Ctrl+Shift' @{} @() $switching
    if ($sentences.Count -gt 0) { Invoke-Group "Telex corpus ($($sentences.Count) sentences)" @{} @() $sentences }
} finally {
    Stop-TestDokey
    Stop-Process -Id $window.Id -Force -ErrorAction SilentlyContinue
    Remove-Item -Path $hostScript -ErrorAction SilentlyContinue
    if (Test-Path "HKCU:\$RegistryKey") { Remove-Item -Path "HKCU:\$RegistryKey" -Recurse -Force }
    if ($restart) {
        Start-Process -FilePath $restart -ArgumentList '--background'
        Write-Host "Started $restart again."
    }
}

Write-Host ''
Write-Host "$($script:passed) passed, $($script:failures.Count) failed, $($script:skipped) skipped (no dokey-cli)."
if ($script:failures.Count -gt 0) {
    Write-Host ''
    $script:failures | ForEach-Object { Write-Host $_ }
    exit 1
}
Write-Host 'Typing matrix passed.'
