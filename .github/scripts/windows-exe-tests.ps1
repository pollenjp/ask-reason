#Requires -Version 7
# The windows and toasts of ask-reason.exe on a real Windows desktop (the Windows CI job): shows them through the
# command line and the hook, clicks their buttons as a person would, checks the answers, the exit codes, the log and
# that the hook does not hold its agent's pipe, and takes the screenshots that the job posts on the pull request.
#
#   pwsh -File .github/scripts/windows-exe-tests.ps1 -Exe crates\ask-reason-win\target\release\ask-reason.exe -Out shots
param(
  [Parameter(Mandatory)] [string] $Exe,
  [Parameter(Mandatory)] [string] $Out
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 3

$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$OutDir = (Resolve-Path $Out).Path

Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls, string name);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string cls, string name);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr ctx);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern IntPtr GetDC(IntPtr h);
  [DllImport("user32.dll")] public static extern int ReleaseDC(IntPtr h, IntPtr dc);
  [DllImport("gdi32.dll")] public static extern bool BitBlt(IntPtr dst, int x, int y, int w, int h, IntPtr src, int sx, int sy, uint rop);
  public static string Text(IntPtr h) { var s = new StringBuilder(512); GetWindowTextW(h, s, 512); return s.ToString(); }
}
'@
# per-monitor aware, so that the rectangles are pixels as the window has them
[void][W]::SetProcessDpiAwarenessContext([IntPtr]::new(-4))

$state = Join-Path ([IO.Path]::GetTempPath()) "ask-reason-tests-$PID"
$roaming = Join-Path $state 'roaming'
New-Item -ItemType Directory -Force -Path $state, $roaming | Out-Null
$env:LOCALAPPDATA = $state
$env:APPDATA = $roaming
$env:ASK_REASON_LANG = 'en'
# Keep automated runs quiet and compact by default; individual tests below override when checking expanded UI or sound.
$env:ASK_REASON_SOUND = 'off'
$env:ASK_REASON_WIN_NOTIFY = 'off'
$env:ASK_REASON_TEST_WINDOW = '1'
Remove-Item Env:ASK_REASON -ErrorAction SilentlyContinue
$failures = [Collections.Generic.List[string]]::new()

function With-Env([hashtable] $vars, [scriptblock] $body) {
  $saved = @{}
  foreach ($k in $vars.Keys) {
    $saved[$k] = [Environment]::GetEnvironmentVariable($k, 'Process')
    [Environment]::SetEnvironmentVariable($k, $vars[$k], 'Process')
  }
  try {
    & $body
  } finally {
    foreach ($k in $saved.Keys) {
      [Environment]::SetEnvironmentVariable($k, $saved[$k], 'Process')
    }
  }
}

function Check([bool] $ok, [string] $what) {
  if ($ok) { Write-Host "ok   $what" } else { Write-Host "FAIL $what"; $failures.Add($what) }
}

# The windows of a class, newest first among equals (FindWindowEx walks the Z order).
function Windows-Of([string] $class) {
  $list = @()
  $h = [IntPtr]::Zero
  for ($i = 0; $i -lt 64; $i++) {
    # [NullString]::Value: PowerShell passes $null to a string parameter as "" (a window titled ""), which matches none
    $h = [W]::FindWindowExW([IntPtr]::Zero, $h, $class, [NullString]::Value)
    if ($h -eq [IntPtr]::Zero) { break }
    if ([W]::IsWindowVisible($h)) { $list += $h }
  }
  , $list
}

function Wait-Window([string] $class, [string] $titlePart, [int] $ms = 10000) {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.ElapsedMilliseconds -lt $ms) {
    foreach ($h in (Windows-Of $class)) {
      if ([W]::Text($h).Contains($titlePart)) { return $h }
    }
    Start-Sleep -Milliseconds 100
  }
  [IntPtr]::Zero
}

function Wait-Gone([IntPtr] $h, [int] $ms = 5000) {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.ElapsedMilliseconds -lt $ms) {
    if (-not [W]::IsWindowVisible($h)) { return $true }
    Start-Sleep -Milliseconds 100
  }
  $false
}

function Shot([IntPtr] $h, [string] $name, [int] $pad = 16) {
  $r = [W+RECT]::new()
  [void][W]::GetWindowRect($h, [ref] $r)
  Shot-Rect ($r.Left - $pad) ($r.Top - $pad) ($r.Right - $r.Left + 2 * $pad) ($r.Bottom - $r.Top + 2 * $pad) $name
}

function Shot-Rect([int] $x, [int] $y, [int] $w, [int] $h, [string] $name) {
  $bmp = [Drawing.Bitmap]::new($w, $h)
  $g = [Drawing.Graphics]::FromImage($bmp)
  # SRCCOPY | CAPTUREBLT: without CAPTUREBLT a layered window (the toast) is left out (CopyFromScreen takes no such flag)
  $dst = $g.GetHdc()
  $src = [W]::GetDC([IntPtr]::Zero)
  [void][W]::BitBlt($dst, 0, 0, $w, $h, $src, $x, $y, 0x40CC0020)
  [void][W]::ReleaseDC([IntPtr]::Zero, $src)
  $g.ReleaseHdc($dst)
  $path = Join-Path $OutDir $name
  $bmp.Save($path, [Drawing.Imaging.ImageFormat]::Png)
  $g.Dispose(); $bmp.Dispose()
  Write-Host "     screenshot $name"
}

function Click-Screen([int] $x, [int] $y) {
  # Calling SetCursorPos twice avoids Windows cross-monitor DPI clamping on the first move.
  [void][W]::SetCursorPos($x, $y)
  Start-Sleep -Milliseconds 30
  [void][W]::SetCursorPos($x, $y)
  Start-Sleep -Milliseconds 80
  [W]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 60
  [W]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
  [void][W]::SetCursorPos(5, 5)
}

# A click (a press and a release) at a point given in DIPs from the client area's bottom right corner.
function Click-FromBottomRight([IntPtr] $h, [double] $dx, [double] $dy) {
  $c = [W+RECT]::new()
  [void][W]::GetClientRect($h, [ref] $c)
  $k = [W]::GetDpiForWindow($h) / 96.0
  $p = [W+POINT]::new()
  $p.X = [int]($c.Right - $dx * $k); $p.Y = [int]($c.Bottom - $dy * $k)
  [void][W]::ClientToScreen($h, [ref] $p)
  Click-Screen $p.X $p.Y
}

# A click (press and release) at a point given in DIPs from the client area's top left corner (inside the header strip).
function Click-FromTopLeft([IntPtr] $h, [double] $dx, [double] $dy) {
  $k = [W]::GetDpiForWindow($h) / 96.0
  $p = [W+POINT]::new()
  $p.X = [int]($dx * $k); $p.Y = [int]($dy * $k)
  [void][W]::ClientToScreen($h, [ref] $p)
  Click-Screen $p.X $p.Y
}

function Client-Dips([IntPtr] $h) {
  $c = [W+RECT]::new()
  [void][W]::GetClientRect($h, [ref] $c)
  $k = [W]::GetDpiForWindow($h) / 96.0
  @(([double]($c.Right - $c.Left) / $k), ([double]($c.Bottom - $c.Top) / $k))
}

# The buttons (window.rs): 110 x 30 DIPs, 8 apart, 16 from the right and 12 from the bottom of the client area.
$stopAt = @((16 + 55), (12 + 15))
$continueAt = @((16 + 110 + 8 + 55), (12 + 15))

# Starts ask-reason.exe with its arguments one by one (.NET quotes them), stdin given, stdout and stderr read in the
# background; returns the process.
function Start-Ask([string[]] $argv, [string] $stdin = '') {
  $si = [Diagnostics.ProcessStartInfo]::new($Exe)
  foreach ($a in $argv) { $si.ArgumentList.Add($a) }
  $si.UseShellExecute = $false
  $si.RedirectStandardInput = $true
  $si.RedirectStandardOutput = $true
  $si.RedirectStandardError = $true
  $p = [Diagnostics.Process]::Start($si)
  $p | Add-Member -NotePropertyName OutTask -NotePropertyValue $p.StandardOutput.ReadToEndAsync()
  $p | Add-Member -NotePropertyName ErrTask -NotePropertyValue $p.StandardError.ReadToEndAsync()
  $p.StandardInput.Write($stdin)
  $p.StandardInput.Close()
  $p
}

# The output of a process that ended, once its stdout is closed (`$null` when it stays open: a process of a window
# holds it).
function Out-Of($p, [int] $ms = 5000) {
  if (-not $p.OutTask.Wait($ms)) { return $null }
  $p.OutTask.Result -replace "`r", ''
}

$themeKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
$origAppsUseLightTheme = $null
if (Test-Path $themeKey) {
  $prop = Get-ItemProperty -Path $themeKey -Name AppsUseLightTheme -ErrorAction SilentlyContinue
  if ($null -ne $prop) { $origAppsUseLightTheme = $prop.AppsUseLightTheme }
}

function Set-Dark([bool] $dark) {
  if (-not (Test-Path $themeKey)) { New-Item -Path $themeKey -Force | Out-Null }
  Set-ItemProperty -Path $themeKey -Name AppsUseLightTheme -Value ([int](-not $dark)) -Type DWord
}

try {
Write-Host "ask-reason.exe: $Exe"
& $Exe --version

# 1. A window that does not wait (a sign-in), shown by `show`, closed by `close` (normal expanded screenshot)
With-Env @{ ASK_REASON_TEST_WINDOW = '0' } {
  Set-Dark $false
  $id = (& $Exe show --id login1 --rule gh-auth-login --agent claude --pid $PID `
      --session 1a2b3c4d-0000-4000-8000-000000000001 --command 'gh auth login --web --hostname github.com' `
      --reason 'Sign in to GitHub so that the release workflow can be pushed') -join ''
  Check ($LASTEXITCODE -eq 0 -and $id -eq 'login1') "show prints the id ($LASTEXITCODE, '$id')"
  $h = Wait-Window 'ask-reason-window' 'Sign in to GitHub'
  Check ($h -ne [IntPtr]::Zero) 'the window of show appears'
  if ($h -ne [IntPtr]::Zero) {
    Start-Sleep -Milliseconds 500
    $cap = [W]::Text($h)
    Check ($cap.StartsWith('ask-reason — ')) "normal window caption starts with app title ('$cap')"
    Shot $h '01-login-light-en.png'
    Check ([W]::GetForegroundWindow() -ne $h) 'the window does not take the focus'
    & $Exe close --id login1
    Check ($LASTEXITCODE -eq 0) 'close exits 0'
    Check (Wait-Gone $h) 'close closes the window'
  }
}

# 2. A window that waits, in Japanese and dark: Continue; it stays without its buttons until close
With-Env @{ ASK_REASON_TEST_WINDOW = '0'; ASK_REASON_LANG = 'ja' } {
  Set-Dark $true
  $p = Start-Ask @('show', '--wait', '--id', 'uac1', '--rule', 'gsudo', '--agent', 'codex', '--pid', "$PID", '--command',
    'gsudo Restart-Service -Name Spooler', '--reason', '印刷が止まったので、印刷スプーラーを再起動する')
  $h = Wait-Window 'ask-reason-window' 'UAC'
  Check ($h -ne [IntPtr]::Zero) 'the window that waits appears'
  if ($h -ne [IntPtr]::Zero) {
    Start-Sleep -Milliseconds 700
    Shot $h '02-uac-wait-dark-ja.png'
    Click-FromBottomRight $h $continueAt[0] $continueAt[1]
    Check ($p.WaitForExit(10000)) 'show --wait returns after Continue'
    Check ($p.ExitCode -eq 0) "Continue: exit code 0 ($($p.ExitCode))"
    Check ((Out-Of $p) -match "uac1`ncontinue") 'Continue: the answer is printed'
    Start-Sleep -Milliseconds 500
    Check ([W]::IsWindowVisible($h)) 'after Continue the window stays'
    Shot $h '03-uac-continued-dark-ja.png'
    & $Exe close --id uac1
    Check (Wait-Gone $h) 'close closes the window after Continue'
  }
  Set-Dark $false
}

# 3. Stop
With-Env @{ ASK_REASON_TEST_WINDOW = '0' } {
  $p = Start-Ask @('show', '--wait', '--id', 'stop1', '--rule', 'gsudo', '--pid', "$PID", '--command', 'gsudo whoami',
    '--reason', 'check the elevated account')
  $h = Wait-Window 'ask-reason-window' 'check the elevated account'
  Check ($h -ne [IntPtr]::Zero) 'the window for Stop appears'
  if ($h -ne [IntPtr]::Zero) {
    Start-Sleep -Milliseconds 700
    Click-FromBottomRight $h $stopAt[0] $stopAt[1]
    Check ($p.WaitForExit(10000)) 'show --wait returns after Stop'
    Check ($p.ExitCode -eq 3) "Stop: exit code 3 ($($p.ExitCode))"
    Check ((Out-Of $p) -match "stop1`nstop") 'Stop: the answer is printed'
    Check (Wait-Gone $h) 'Stop closes the window'
  }
}

# 4. No answer in time (runs in default compact test mode)
$p = Start-Ask @('show', '--wait', '--timeout', '2', '--id', 'late1', '--pid', "$PID", '--reason', 'nobody answers')
$h = Wait-Window 'ask-reason-window' 'nobody answers'
Check ($p.WaitForExit(15000)) 'show --wait returns when the time is up'
Check ($p.ExitCode -eq 3) "no answer: exit code 3 ($($p.ExitCode))"
Check ((Out-Of $p) -match "late1`ntimeout") 'no answer: timeout is printed'
if ($h -ne [IntPtr]::Zero) { Check (Wait-Gone $h) 'the window goes when the time is up' }

# 5. A click right after the window appears does not count
With-Env @{ ASK_REASON_TEST_WINDOW = '0' } {
  $p = Start-Ask @('show', '--wait', '--timeout', '6', '--id', 'early1', '--pid', "$PID", '--reason', 'an early click')
  $h = Wait-Window 'ask-reason-window' 'an early click'
  if ($h -ne [IntPtr]::Zero) {
    Click-FromBottomRight $h $continueAt[0] $continueAt[1]
    Start-Sleep -Milliseconds 300
    Check (-not $p.HasExited) 'a click within 400 ms of the window does not answer'
    Start-Sleep -Milliseconds 400
    Click-FromBottomRight $h $stopAt[0] $stopAt[1]
    Check ($p.WaitForExit(10000) -and $p.ExitCode -eq 3) 'a later click answers'
  }
}

# 6. A toast (normal palette screenshot)
With-Env @{ ASK_REASON_TEST_WINDOW = '0' } {
  $null = & $Exe show --toast --id toast1 --rule az-login --agent agy --pid $PID --command 'az login' `
    --reason 'Sign in to Azure to read the storage account keys'
  Check ($LASTEXITCODE -eq 0) 'show --toast exits 0'
  $t = Wait-Window 'ask-reason-toast' 'Azure' 3000
  Check ($t -ne [IntPtr]::Zero) 'the toast appears'
  if ($t -ne [IntPtr]::Zero) {
    Start-Sleep -Milliseconds 300
    Shot $t '04-toast.png' 12
    Check (Wait-Gone $t 8000) 'the toast goes after a few seconds'
  }
}

# 7. Two windows at once: the second goes under the first (normal palette screenshot)
With-Env @{ ASK_REASON_TEST_WINDOW = '0' } {
  $null = & $Exe show --id two1 --rule gh-auth-login --pid $PID --command 'gh auth login' --reason 'first: sign in to GitHub'
  $null = & $Exe show --id two2 --rule aws-sso-login --agent codex --pid $PID --command 'aws sso login --profile dev' `
    --reason 'second: sign in to AWS for the deploy'
  $a = Wait-Window 'ask-reason-window' 'first: sign in'
  $b = Wait-Window 'ask-reason-window' 'second: sign in'
  if ($a -ne [IntPtr]::Zero -and $b -ne [IntPtr]::Zero) {
    Start-Sleep -Milliseconds 300
    $ra = [W+RECT]::new(); $rb = [W+RECT]::new()
    [void][W]::GetWindowRect($a, [ref] $ra); [void][W]::GetWindowRect($b, [ref] $rb)
    # under the first, or left of it when the screen is too short for both in one column
    $apart = ($rb.Top -ge $ra.Bottom) -or ($rb.Right -le $ra.Left)
    Check $apart "the second window does not cover the first (first $($ra.Left),$($ra.Top)-$($ra.Right),$($ra.Bottom); second $($rb.Left),$($rb.Top)-$($rb.Right),$($rb.Bottom))"
    $left = [Math]::Min($ra.Left, $rb.Left) - 16
    $top = [Math]::Min($ra.Top, $rb.Top) - 16
    Shot-Rect $left $top ([Math]::Max($ra.Right, $rb.Right) - $left + 16) ([Math]::Max($ra.Bottom, $rb.Bottom) - $top + 16) '05-two-windows.png'
  } else {
    Check $false 'both windows appear'
  }
  & $Exe close --id two1
  & $Exe close --id two2
}

# 8. run: the window stays while the command runs, and goes with it; the exit code is the command's
$p = Start-Ask @('run', '--reason', 'ping three times, then exit 5', '--', 'cmd', '/d', '/c', 'ping -n 3 127.0.0.1 >nul & exit 5')
$h = Wait-Window 'ask-reason-window' 'ping three times'
Check ($h -ne [IntPtr]::Zero) 'the window of run appears'
Check ($p.WaitForExit(20000)) 'run returns'
Check ($p.ExitCode -eq 5) "run exits with the command's code ($($p.ExitCode))"
if ($h -ne [IntPtr]::Zero) { Check (Wait-Gone $h) 'the window of run goes with the command' }
$null = & $Exe run -- no-such-command-for-ask-reason
Check ($LASTEXITCODE -eq 127) "run of a missing command: 127 ($LASTEXITCODE)"

# 9. The hook of Claude Code before and after a command: it returns at once (the window does not hold its stdout),
# the window stays while the command runs, and the hook after closes it
$pre = @{
  session_id = 'hook-session'; hook_event_name = 'PreToolUse'; permission_mode = 'default'; tool_name = 'PowerShell'
  tool_input = @{ command = 'gh auth login --web'; description = 'Sign in to GitHub to open the pull request' }
  tool_use_id = 'toolu_hook_1'; cwd = (Get-Location).Path
} | ConvertTo-Json -Compress
$sw = [Diagnostics.Stopwatch]::StartNew()
$p = Start-Ask @('hook', 'claude') $pre
$exited = $p.WaitForExit(15000)
$out = Out-Of $p
$elapsed = $sw.Elapsed.TotalSeconds
Check ($exited -and $p.ExitCode -eq 0) "the hook exits 0 at once ($([Math]::Round($elapsed, 1)) s)"
Check ($null -ne $out) 'the hook closes its stdout although its window stays (the window does not hold the pipe)'
Check ($out -eq '') "the hook lets the command go on ('$out')"
$h = Wait-Window 'ask-reason-window' 'open the pull request' 3000
Check ($h -ne [IntPtr]::Zero) 'the window of the hook is up after the hook returned'
$post = $pre.Replace('PreToolUse', 'PostToolUse')
$p = Start-Ask @('hook', 'claude') $post
Check ($p.WaitForExit(15000) -and $p.ExitCode -eq 0) 'the hook after the command exits 0'
if ($h -ne [IntPtr]::Zero) { Check (Wait-Gone $h) 'the hook after the command closes the window' }
# Claude Code's dontAsk and plan modes are no different
$mode = '"permission_mode":"default"'
Check ($pre.Contains($mode)) 'the call of the hook carries its mode'
$n = 1
foreach ($m in 'dontAsk', 'plan') {
  $n++
  $inMode = $pre.Replace($mode, '"permission_mode":"' + $m + '"').Replace('toolu_hook_1', "toolu_hook_$n").Replace('open the pull request', "push the fix in $m mode")
  Check ($inMode.Contains('"permission_mode":"' + $m + '"')) "the call carries the $m mode"
  $p = Start-Ask @('hook', 'claude') $inMode
  Check ($p.WaitForExit(15000) -and $p.ExitCode -eq 0 -and (Out-Of $p) -eq '') "the hook in $m mode lets the command go on"
  $h = Wait-Window 'ask-reason-window' "push the fix in $m mode" 3000
  Check ($h -ne [IntPtr]::Zero) "the window of the hook is up in $m mode"
  $inModePost = $inMode.Replace('PreToolUse', 'PostToolUse')
  $p = Start-Ask @('hook', 'claude') $inModePost
  Check ($p.WaitForExit(15000) -and $p.ExitCode -eq 0) "the hook after the command exits 0 in $m mode"
  if ($h -ne [IntPtr]::Zero) { Check (Wait-Gone $h) "the hook after the command closes the window in $m mode" }
}
# A retry: after Continue, the same command with op-reason's variables in front (Claude Code's auto mode leaves a call
# that a hook rewrote for the agent to run again) takes that window over: no second window, and the hook after the
# retry closes it
$why = 'Check the elevated account before the retry'
function Retry-Call([string] $event, [string] $command, [string] $id) {
  @{
    session_id = 'retry-session'; hook_event_name = $event; permission_mode = 'auto'; tool_name = 'PowerShell'
    tool_input = @{ command = $command; description = $why }; tool_use_id = $id; cwd = (Get-Location).Path
  } | ConvertTo-Json -Compress
}
With-Env @{ ASK_REASON_TEST_WINDOW = '0' } {
  $p = Start-Ask @('hook', 'claude') (Retry-Call 'PreToolUse' 'gsudo whoami' 'toolu_retry_1')
  $h = Wait-Window 'ask-reason-window' $why
  Check ($h -ne [IntPtr]::Zero) 'the window of the hook that waits appears'
  if ($h -ne [IntPtr]::Zero) {
    Start-Sleep -Milliseconds 700
    Click-FromBottomRight $h $continueAt[0] $continueAt[1]
    Check ($p.WaitForExit(15000) -and $p.ExitCode -eq 0 -and (Out-Of $p) -eq '') 'Continue lets the first call go on'
    $op = "`$env:OPREASON_SSH_REASON = '$why'; `$env:OPREASON_SSH_REASON_SOURCE = 'powershell-description'; gsudo whoami"
    $p = Start-Ask @('hook', 'claude') (Retry-Call 'PreToolUse' $op 'toolu_retry_2')
    Check ($p.WaitForExit(15000) -and $p.ExitCode -eq 0 -and (Out-Of $p) -eq '') 'the retry goes on without a new answer'
    Start-Sleep -Milliseconds 1500
    $n = 0
    foreach ($w in (Windows-Of 'ask-reason-window')) { if ([W]::Text($w).Contains($why)) { $n++ } }
    Check ($n -eq 1) "the retry opens no second window ($n)"
    Check ([W]::IsWindowVisible($h)) 'the first window stays for the retry'
    $p = Start-Ask @('hook', 'claude') (Retry-Call 'PostToolUse' $op 'toolu_retry_2')
    Check ($p.WaitForExit(15000) -and $p.ExitCode -eq 0) 'the hook after the retry exits 0'
    Check (Wait-Gone $h) 'the hook after the retry closes the first window'
  }
}
# Codex gives no description: a command without a reason is denied, with how to give one
$codex = @{
  session_id = 's'; hook_event_name = 'PreToolUse'; permission_mode = 'default'; tool_name = 'Bash'
  tool_input = @{ command = 'gsudo whoami' }; tool_use_id = 'call_1'
} | ConvertTo-Json -Compress
$p = Start-Ask @('hook', 'codex') $codex
[void]$p.WaitForExit(15000)
$out = Out-Of $p
Check ($out -match '"permissionDecision":"deny"' -and $out -match 'ASK_REASON') "codex without a reason is denied ($out)"

# 10. The log
$log = (& $Exe log --json) -join "`n"
Check ($log -match '"rule":"gh-auth-login"' -and $log -match '"result":"continued"' -and $log -match '"result":"stopped"' -and
  $log -match '"result":"timeout"' -and $log -match '"result":"denied"' -and $log -match '"result":"retry"') 'the log has the calls'

# 11. Notification sound (list, get, set, off, default) — clear ASK_REASON_SOUND so defaults/settings are checked directly
With-Env @{ ASK_REASON_SOUND = $null } {
  $list = (& $Exe sound list) -join "`n"
  Check ($LASTEXITCODE -eq 0 -and $list -match 'crystal-ask\s+\(default\)' -and $list -match 'minimal-op') 'sound list shows the built-in presets'
  $get0 = (& $Exe sound get) -join "`n"
  Check ($LASTEXITCODE -eq 0 -and $get0 -match 'crystal-ask \(default\)') 'sound get shows the default before settings.json exists'
  $null = & $Exe sound set marimba-ask
  Check ($LASTEXITCODE -eq 0) 'sound set marimba-ask exits 0'
  $get1 = (& $Exe sound) -join "`n"
  Check ($LASTEXITCODE -eq 0 -and $get1 -match 'marimba-ask \(settings\.json\)') 'sound shows the saved preset'
  $null = & $Exe sound set off
  Check ($LASTEXITCODE -eq 0) 'sound set off exits 0'
  $testOff = (& $Exe sound test) -join "`n"
  Check ($LASTEXITCODE -eq 0 -and $testOff -match 'off') 'sound test with off exits 0 without playing'
  $null = & $Exe sound set default
  Check ($LASTEXITCODE -eq 0) 'sound set default exits 0'
  $settingsPath = Join-Path $state 'ask-reason\settings.json'
  $settingsJson = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
  Check ($settingsJson.v -eq 1 -and -not ($settingsJson.PSObject.Properties.Name -contains 'sound')) 'sound set default removes sound from settings.json'
}

# 12. Test mode (initial collapsed card + [TEST] caption + dashed border) and header click accordion toggle
Set-Dark $true
$p = Start-Ask @('show', '--wait', '--id', 'acc1', '--rule', 'gsudo', '--agent', 'claude', '--pid', "$PID",
  '--command', 'gsudo Restart-Service -Name Spooler',
  '--reason', 'Verify accordion collapse and expand in test mode')
$h = Wait-Window 'ask-reason-window' 'Verify accordion collapse'
Check ($h -ne [IntPtr]::Zero) 'test-mode window appears'
if ($h -ne [IntPtr]::Zero) {
  Start-Sleep -Milliseconds 500
  $cap = [W]::Text($h)
  Check ($cap.StartsWith('[TEST] ask-reason — ')) "test-mode caption starts with [TEST] ask-reason ('$cap')"
  $sz0 = Client-Dips $h
  Check ($sz0[1] -ge 60 -and $sz0[1] -le 82) "test-mode window opens collapsed ($([Math]::Round($sz0[1], 1)) DIP)"
  Shot $h '06-test-collapsed-dark-en.png'

  # Click header strip to expand
  Click-FromTopLeft $h 120 32
  Start-Sleep -Milliseconds 400
  $sz1 = Client-Dips $h
  Check ($sz1[1] -gt ($sz0[1] + 100)) "clicking header expands the window ($([Math]::Round($sz0[1], 1)) -> $([Math]::Round($sz1[1], 1)) DIP)"
  Check ([Math]::Abs($sz1[0] - $sz0[0]) -le 2) "expanding preserves window width ($([Math]::Round($sz0[0], 1)) vs $([Math]::Round($sz1[0], 1)) DIP)"
  Check ([W]::GetForegroundWindow() -ne $h) 'header click does not steal focus'
  Shot $h '07-test-expanded-dark-en.png'

  # Click header strip again to re-collapse
  Click-FromTopLeft $h 120 32
  Start-Sleep -Milliseconds 400
  $sz2 = Client-Dips $h
  Check ([Math]::Abs($sz2[1] - $sz0[1]) -le 2) "clicking header again collapses back ($([Math]::Round($sz2[1], 1)) DIP)"

  & $Exe close --id acc1
  Check (Wait-Gone $h) 'close closes the test-mode window'
  [void]$p.WaitForExit(5000)
}
Set-Dark $false

# 13. Color settings CLI (list, get, set, preview, reset)
$clist = (& $Exe color list) -join "`n"
Check ($LASTEXITCODE -eq 0 -and $clist -match '\bamber\b' -and $clist -match '\bblue\b' -and $clist -match '\bheader_bg\b' -and $clist -match '\bcritical\b') 'color list shows presets and roles'
$cget0 = (& $Exe color get) -join "`n"
Check ($LASTEXITCODE -eq 0 -and $cget0 -match '\[normal\] preset: default \(amber\)' -and $cget0 -match '\[test\] preset: default \(test\)') 'color get shows defaults'
$null = & $Exe color set normal preset teal
Check ($LASTEXITCODE -eq 0) 'color set normal preset teal exits 0'
$null = & $Exe color set normal dark header_bg '#1A2B3C'
Check ($LASTEXITCODE -eq 0) 'color set normal dark header_bg exits 0'
$cget1 = (& $Exe color get --mode normal --theme dark) -join "`n"
Check ($LASTEXITCODE -eq 0 -and $cget1 -match 'header_bg\s+#1a2b3c\s+\(custom\)') 'color get reflects custom override'
$prevId = (& $Exe color preview) -join ''
Check ($LASTEXITCODE -eq 0 -and $prevId.Trim().Length -gt 0) "color preview opens normal preview ('$prevId')"
$hp = Wait-Window 'ask-reason-window' 'color preview' 5000
if ($hp -ne [IntPtr]::Zero) {
  $pCap = [W]::Text($hp)
  Check ($pCap.StartsWith('ask-reason — ')) "color preview opens normal window ('$pCap')"
  & $Exe close --id $prevId.Trim()
  Check (Wait-Gone $hp) 'close closes normal preview'
}
$prevTestId = (& $Exe color preview --test) -join ''
Check ($LASTEXITCODE -eq 0 -and $prevTestId.Trim().Length -gt 0) "color preview --test opens test preview ('$prevTestId')"
$hpt = Wait-Window 'ask-reason-window' '[TEST] ask-reason' 5000
if ($hpt -ne [IntPtr]::Zero) {
  $ptSz = Client-Dips $hpt
  Check ($ptSz[1] -ge 60 -and $ptSz[1] -le 82) "color preview --test opens collapsed ($([Math]::Round($ptSz[1], 1)) DIP)"
  & $Exe close --id $prevTestId.Trim()
  Check (Wait-Gone $hpt) 'close closes test preview'
}
$null = & $Exe color reset
Check ($LASTEXITCODE -eq 0) 'color reset exits 0'
$settingsPath = Join-Path $state 'ask-reason\settings.json'
$settingsJson = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
Check ($settingsJson.v -eq 1 -and -not ($settingsJson.PSObject.Properties.Name -contains 'colors')) 'color reset removes colors from settings.json'

# 14. Settings CLI, test-mode notification suppression, Start Menu shortcut, and no-args terminal usage
$noArgs = Start-Ask @()
Check ($noArgs.WaitForExit(10000) -and $noArgs.ExitCode -eq 2) "no args in terminal/redirected stdout exits 2 ($($noArgs.ExitCode))"
With-Env @{ ASK_REASON_WIN_NOTIFY = $null; ASK_REASON_LANG = $null; ASK_REASON_TEST_WINDOW = '1' } {
  $sgetTest = (& $Exe settings get) -join "`n"
  Check ($LASTEXITCODE -eq 0 -and $sgetTest -match 'Win notify:\s+off \(ASK_REASON_TEST_WINDOW\)') 'test mode suppresses Windows notifications'
}
With-Env @{ ASK_REASON_WIN_NOTIFY = $null; ASK_REASON_LANG = $null; ASK_REASON_TEST_WINDOW = '0' } {
  $sget0 = (& $Exe settings get) -join "`n"
  Check ($LASTEXITCODE -eq 0 -and $sget0 -match 'Language:\s+auto \(effective: en\)' -and $sget0 -match 'Win notify:\s+on \(default\)') 'settings get shows defaults'
  $null = & $Exe settings set win-notify off
  Check ($LASTEXITCODE -eq 0) 'settings set win-notify off exits 0'
  $null = & $Exe settings set lang ja
  Check ($LASTEXITCODE -eq 0) 'settings set lang ja exits 0'
  $sgetJa = (& $Exe settings get) -join "`n"
  Check ($LASTEXITCODE -eq 0 -and $sgetJa -match '言語:' -and $sgetJa -match 'off \(settings\.json\)') 'saved lang and win_notify take effect when env vars are unset'
  # Start Menu shortcut creation & removal in isolated APPDATA
  $null = & $Exe settings set start-menu on
  $lnkPath = Join-Path $roaming 'Microsoft\Windows\Start Menu\Programs\ask-reason.lnk'
  Check ($LASTEXITCODE -eq 0 -and (Test-Path -LiteralPath $lnkPath)) 'settings set start-menu on creates ask-reason.lnk'
  if (Test-Path -LiteralPath $lnkPath) {
    $wsh = New-Object -ComObject WScript.Shell
    try {
      $lnk = $wsh.CreateShortcut($lnkPath)
      Check ($lnk.TargetPath -eq $Exe -and $lnk.Arguments.Trim() -eq 'settings') "shortcut targets exe with settings ('$($lnk.TargetPath)' '$($lnk.Arguments)')"
    } finally {
      [void][Runtime.InteropServices.Marshal]::ReleaseComObject($wsh)
    }
  }
  $null = & $Exe settings set start-menu off
  Check ($LASTEXITCODE -eq 0 -and -not (Test-Path -LiteralPath $lnkPath)) 'settings set start-menu off removes ask-reason.lnk'
  $null = & $Exe settings set lang auto
  $null = & $Exe settings set win-notify on
  Check ($LASTEXITCODE -eq 0) 'settings reset lang/win-notify exits 0'
}

# 15. Native Win32 Settings Window GUI (Light EN, single-instance check, Dark JA)
With-Env @{ ASK_REASON_LANG = $null; ASK_REASON_WIN_NOTIFY = 'off'; ASK_REASON_TEST_WINDOW = '0' } {
  Set-Dark $false
  $null = & $Exe settings set lang en
  $null = & $Exe settings
  Check ($LASTEXITCODE -eq 0) 'ask-reason settings exits 0 immediately'
  $hs = Wait-Window 'ask-reason-settings' 'ask-reason settings' 8000
  Check ($hs -ne [IntPtr]::Zero) 'settings window appears (Light EN)'
  if ($hs -ne [IntPtr]::Zero) {
    Start-Sleep -Milliseconds 600
    Shot $hs '08-settings-light-en.png' 12
    # Launching a second time foregrounds the existing window without creating a second one
    $null = & $Exe settings
    Start-Sleep -Milliseconds 300
    $wins = Windows-Of 'ask-reason-settings'
    Check ($wins.Count -eq 1) "single settings window instance ($($wins.Count))"
    [void][W]::PostMessageW($hs, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
    Check (Wait-Gone $hs 5000) 'settings window closes on WM_CLOSE'
  }

  Set-Dark $true
  $null = & $Exe settings set lang ja
  $null = & $Exe settings
  $hsJa = Wait-Window 'ask-reason-settings' 'ask-reason の設定' 8000
  Check ($hsJa -ne [IntPtr]::Zero) 'settings window appears (Dark JA)'
  if ($hsJa -ne [IntPtr]::Zero) {
    Start-Sleep -Milliseconds 600
    Shot $hsJa '09-settings-dark-ja.png' 12
    [void][W]::PostMessageW($hsJa, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
    Check (Wait-Gone $hsJa 5000) 'Dark JA settings window closes on WM_CLOSE'
  }
  $null = & $Exe settings set lang auto
  Set-Dark $false
}

Write-Host ''
if ($failures.Count -gt 0) {
  Write-Host "$($failures.Count) check(s) failed:"
  $failures | ForEach-Object { Write-Host "  $_" }
  exit 1
}
Write-Host 'all checks passed'
} finally {
  if ($null -ne $origAppsUseLightTheme) {
    Set-ItemProperty -Path $themeKey -Name AppsUseLightTheme -Value $origAppsUseLightTheme -Type DWord -ErrorAction SilentlyContinue
  }
}
