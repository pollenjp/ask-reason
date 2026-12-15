#Requires -Version 7
# Adapted from op-reason (tests/windows/msi-install.test.ps1).
#
# Installs, changes, upgrades and uninstalls ask-reason-windows.msi without its window (msiexec /qn), as the READMEs
# tell, and checks what each step leaves: the files (those of ask-reason-windows.zip), the user's PATH, the products
# that Windows Installer registered for the MSI's UpgradeCode, and the rules and the log in %LOCALAPPDATA%\ask-reason,
# which no step may touch. It makes two more MSIs of the same files with windows-msi.ps1 (so it needs WiX Toolset v3):
# a newer version, and another build of that version.
#
# The pull request job (windows-exe.yml) runs it on a runner of its own. It changes the user's PATH and puts it back at
# the end; it stops before it changes anything when an ask-reason MSI is installed or the default folder exists.
#
#   pwsh -File .github/scripts/windows-msi-tests.ps1 -Msi dist\ask-reason-windows.msi -Zip dist\ask-reason-windows.zip
#
# -Logs keeps the logs of msiexec (/l*v) in that folder.
param(
  [Parameter(Mandatory)] [string] $Msi,
  [Parameter(Mandatory)] [string] $Zip,
  [string] $Logs = ''
)
$ErrorActionPreference = 'Stop'

$Msi = (Resolve-Path -LiteralPath $Msi).Path
$Zip = (Resolve-Path -LiteralPath $Zip).Path
$root = (Resolve-Path "$PSScriptRoot/../..").Path
[xml] $source = Get-Content -LiteralPath (Join-Path $root 'installer/windows/ask-reason.wxs') -Raw
$upgradeCode = "{$($source.Wix.Product.UpgradeCode)}"

$defaultDir = Join-Path $env:LOCALAPPDATA 'Programs\ask-reason'
$stateDir = Join-Path $env:LOCALAPPDATA 'ask-reason'
$startMenuShortcut = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\ask-reason.lnk'
$appKey = 'HKCU:\Software\pollenjp\ask-reason'
# Under LOCALAPPDATA, not TEMP: on GitHub's runners TEMP is a short (8.3) path, and a folder given to msiexec stays as
# it is given in what the tests compare
$work = Join-Path $env:LOCALAPPDATA ('Temp\ask-reason-msi-tests-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
$Logs = if ($Logs) { [IO.Path]::GetFullPath($Logs, (Get-Location).Path) } else { Join-Path $work 'logs' }
$customDir = Join-Path $work 'custom folder\ask-reason'
$sentinel = Join-Path $work 'not-ask-reason'   # a PATH entry of the user's own, which no step may remove

$script:failures = 0
function Check([string] $Name, [bool] $Ok, [string] $Detail = '') {
  if ($Ok) {
    Write-Host "  ok   $Name"
  } else {
    $script:failures++
    Write-Host "  FAIL $Name"
    if ($Detail) { Write-Host ('       ' + ($Detail.Trim() -replace "`n", "`n       ")) }
  }
}

# Windows Installer's API (COM). Its properties take arguments, which PowerShell's COM binding does not find:
# InvokeMember. The comma returns a collection (RelatedProducts' StringList) as one object: the output of a function
# would unroll it, into nothing when it is empty.
$installer = New-Object -ComObject WindowsInstaller.Installer
function Get-ComProperty($Object, [string] $Name, [object[]] $Arguments = @()) {
  , $Object.GetType().InvokeMember($Name, [Reflection.BindingFlags]::GetProperty, $null, $Object, $Arguments)
}

# The products registered for the UpgradeCode: ProductCode, version, name, and whether the install is the user's own
function Get-Products {
  $list = Get-ComProperty $installer 'RelatedProducts' @($upgradeCode)
  $count = [int] (Get-ComProperty $list 'Count')
  for ($i = 0; $i -lt $count; $i++) {
    $code = [string] (Get-ComProperty $list 'Item' @($i))
    [pscustomobject] @{
      Code = $code
      Version = [string] (Get-ComProperty $installer 'ProductInfo' @($code, 'VersionString'))
      Name = [string] (Get-ComProperty $installer 'ProductInfo' @($code, 'ProductName'))
      PerUser = [string] (Get-ComProperty $installer 'ProductInfo' @($code, 'AssignmentType')) -eq '0'
    }
  }
}

# The Word Count of an MSI's summary information; 8 is "elevated privileges are not required" (no UAC prompt)
function Get-WordCount([string] $Path) {
  $info = Get-ComProperty $installer 'SummaryInformation' @($Path, 0)
  try {
    [int] (Get-ComProperty $info 'Property' @(15))
  } finally {
    [void] [Runtime.InteropServices.Marshal]::ReleaseComObject($info)
  }
}

# Runs msiexec without its window and with a verbose log, waits for it, and returns its exit code. The arguments are one
# command line, as msiexec reads it (a value with spaces in double quotes).
function Invoke-Msiexec([string] $Step, [string] $Arguments) {
  $log = Join-Path $Logs "$Step.log"
  for ($try = 1; ; $try++) {
    $p = Start-Process -FilePath msiexec.exe -ArgumentList "$Arguments /qn /l*v `"$log`"" -Wait -PassThru -NoNewWindow
    # 1618: another installation runs (the end of the previous one): wait and try again
    if ($p.ExitCode -ne 1618 -or $try -ge 10) { break }
    Start-Sleep -Seconds 3
  }
  Write-Host "  msiexec $Arguments -> $($p.ExitCode)"
  $p.ExitCode
}

# The text of a log of msiexec: UTF-16 (with or without a byte order mark), or 8-bit
function Read-Log([string] $Step) {
  $log = Join-Path $Logs "$Step.log"
  if (-not (Test-Path -LiteralPath $log)) { return '' }
  $bytes = [IO.File]::ReadAllBytes($log)
  if ($bytes.Length -ge 2 -and (($bytes[0] -eq 0xFF -and $bytes[1] -eq 0xFE) -or $bytes[1] -eq 0)) {
    [Text.Encoding]::Unicode.GetString($bytes).TrimStart([char] 0xFEFF)
  } else {
    [Text.Encoding]::UTF8.GetString($bytes)
  }
}

# The lines before the first failed action of a log of msiexec (or its end), for a check that failed
function Get-LogTail([string] $Step) {
  $lines = @((Read-Log $Step) -split "`r?`n")
  $at = $lines.Count - 1
  for ($i = 0; $i -lt $lines.Count; $i++) {
    if ($lines[$i] -match 'Return value 3\.') { $at = $i; break }
  }
  ($lines[[Math]::Max(0, $at - 25)..$at]) -join "`n"
}

# Relative path -> SHA-256 of the files under a folder (empty when it does not exist)
function Get-Tree([string] $Dir) {
  $tree = @{}
  if (Test-Path -LiteralPath $Dir) {
    foreach ($f in Get-ChildItem -LiteralPath $Dir -Recurse -File -Force) {
      $hash = (Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash
      $tree[[IO.Path]::GetRelativePath($Dir, $f.FullName)] = $hash
    }
  }
  $tree
}
function Test-SameTree([hashtable] $A, [hashtable] $B) {
  if ($A.Count -ne $B.Count) { return $false }
  foreach ($k in $A.Keys) { if (-not $B.ContainsKey($k) -or $B[$k] -ne $A[$k]) { return $false } }
  $true
}
function Format-Tree([hashtable] $Tree) { ($Tree.Keys | Sort-Object) -join ', ' }

# The user's PATH entries, and how many of them name a folder (in any case, with or without a trailing \)
function Get-UserPath {
  @(([Environment]::GetEnvironmentVariable('Path', 'User') ?? '') -split ';' | Where-Object { $_ })
}
function Get-PathCount([string] $Dir, [string] $Target = 'User') {
  $want = $Dir.TrimEnd('\').ToLowerInvariant()
  $entries = ([Environment]::GetEnvironmentVariable('Path', $Target) ?? '') -split ';'
  @($entries | Where-Object { $_.Trim().TrimEnd('\').ToLowerInvariant() -eq $want }).Count
}

# Runs a program with the PATH that a program started now gets (the machine's, then the user's), as a new terminal
# does
function Invoke-Fresh([string] $File, [string[]] $Arguments) {
  $psi = [Diagnostics.ProcessStartInfo]::new($File)
  foreach ($a in $Arguments) { $psi.ArgumentList.Add($a) }
  $psi.UseShellExecute = $false
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  $psi.WorkingDirectory = $work
  $machine = [Environment]::GetEnvironmentVariable('Path', 'Machine')
  $user = [Environment]::GetEnvironmentVariable('Path', 'User')
  $psi.Environment['PATH'] = (@($machine, $user) | Where-Object { $_ }) -join ';'
  $p = [Diagnostics.Process]::Start($psi)
  $out = $p.StandardOutput.ReadToEnd()
  $err = $p.StandardError.ReadToEnd()
  $p.WaitForExit()
  [pscustomobject] @{ Code = $p.ExitCode; Out = $out.Trim(); Err = $err.Trim() }
}

# What an installed copy must look like: one product of the version, for the user, the zip's files in the folder, the
# folder in the user's PATH once (or not at all) and never in the machine's, the Start Menu shortcut present (or not),
# and the user's own entry still there
function Test-Installed([string] $Version, [string] $Dir, [bool] $InPath, [bool] $HasShortcut = $true, [string] $Code = '') {
  $products = @(Get-Products)
  $one = $products.Count -eq 1 -and $products[0].Name -eq 'ask-reason' -and $products[0].Version -eq $Version
  $one = $one -and $products[0].PerUser -and (-not $Code -or $products[0].Code -eq $Code)
  Check "one product is registered, ask-reason $Version, installed for the user" $one ($products | Format-List | Out-String)
  $tree = Get-Tree $Dir
  Check "$Dir holds the files of the zip, and nothing else" (Test-SameTree $tree $zipTree) "has: $(Format-Tree $tree)"
  Check "the user PATH has the folder $(if ($InPath) { 'once' } else { 'not' })" `
    ((Get-PathCount $Dir) -eq [int] $InPath) ((Get-UserPath) -join "`n")
  Check 'the machine PATH does not have the folder' ((Get-PathCount $Dir 'Machine') -eq 0)
  Check "the user's own PATH entry is still there" ((Get-PathCount $sentinel) -eq 1) ((Get-UserPath) -join "`n")
  $shortcutExists = Test-Path -LiteralPath $startMenuShortcut
  if ($HasShortcut) {
    $wantTarget = Join-Path $Dir 'ask-reason.exe'
    $targetOk = $false
    $detail = 'shortcut missing'
    if ($shortcutExists) {
      $shell = New-Object -ComObject WScript.Shell
      try {
        $lnk = $shell.CreateShortcut($startMenuShortcut)
        $targetOk = ($lnk.TargetPath -eq $wantTarget) -and ($lnk.Arguments.Trim() -eq 'settings')
        $detail = "TargetPath='$($lnk.TargetPath)' Arguments='$($lnk.Arguments)'"
      } finally {
        [void] [Runtime.InteropServices.Marshal]::ReleaseComObject($shell)
      }
    }
    Check 'Start Menu shortcut points to ask-reason.exe settings' ($shortcutExists -and $targetOk) $detail
  } else {
    Check 'Start Menu shortcut is absent' (-not $shortcutExists) $startMenuShortcut
  }
  $products
}

# What the uninstall must leave: no product, no folder, no PATH entry, no Start Menu shortcut, no key of the installer,
# the user's own entry and the rules and the log as they were
function Test-Uninstalled([string] $Dir) {
  $products = @(Get-Products)
  Check 'no product is registered' ($products.Count -eq 0) ($products | Format-List | Out-String)
  Check "$Dir is gone" (-not (Test-Path -LiteralPath $Dir))
  Check 'the user PATH no longer has the folder' ((Get-PathCount $Dir) -eq 0) ((Get-UserPath) -join "`n")
  Check 'Start Menu shortcut is gone' (-not (Test-Path -LiteralPath $startMenuShortcut))
  Check "the user's own PATH entry is still there" ((Get-PathCount $sentinel) -eq 1) ((Get-UserPath) -join "`n")
  Check "the installer's registry key is gone" (-not (Test-Path -LiteralPath $appKey))
  foreach ($f in $state.Keys) {
    Check "$f is as it was" ((Test-Path -LiteralPath $f) -and (Get-FileHash -LiteralPath $f).Hash -eq $state[$f])
  }
}

if (@(Get-Products).Count -ne 0) { throw "an ask-reason MSI is installed: uninstall it before these tests" }
if (Test-Path -LiteralPath $defaultDir) { throw "$defaultDir exists: remove it before these tests" }
if (Test-Path -LiteralPath $startMenuShortcut) { throw "$startMenuShortcut exists: remove it before these tests" }

$envKey = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
$savedPath = $envKey.GetValue('Path', $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
$savedKind = [Microsoft.Win32.RegistryValueKind]::ExpandString
if ($null -ne $savedPath) { $savedKind = $envKey.GetValueKind('Path') }
$state = @{}   # the rules and the log: path -> SHA-256 before the tests
$made = @()    # those that the tests made
$stateDirMade = -not (Test-Path -LiteralPath $stateDir)

try {
  New-Item -ItemType Directory -Force -Path $work, $Logs | Out-Null
  $envKey.SetValue('Path', $(if ($savedPath) { "$savedPath;$sentinel" } else { $sentinel }), $savedKind)
  New-Item -ItemType Directory -Force -Path $stateDir | Out-Null
  foreach ($f in @((Join-Path $stateDir 'rules.json'), (Join-Path $stateDir 'log.jsonl'))) {
    if (-not (Test-Path -LiteralPath $f)) {
      $content = if ($f.EndsWith('.json')) { '{ "rules": [] }' } else { '{}' }
      Set-Content -LiteralPath $f -Value $content -Encoding utf8NoBOM
      $made += $f
    }
    $state[$f] = (Get-FileHash -LiteralPath $f).Hash
  }

  # The zip's files, and the version that its ask-reason.exe prints
  Add-Type -AssemblyName System.IO.Compression.FileSystem
  [IO.Compression.ZipFile]::ExtractToDirectory($Zip, (Join-Path $work 'zip'))
  $zipTree = Get-Tree (Join-Path $work 'zip\ask-reason-windows')
  $printed = (& (Join-Path $work 'zip\ask-reason-windows\ask-reason.exe') --version) -join "`n"
  if (-not ($printed -match '^ask-reason (\d+)\.(\d+)\.(\d+)$')) { throw "ask-reason.exe --version printed '$printed'" }
  $version = "$($Matches[1]).$($Matches[2]).$($Matches[3])"
  $next = "$($Matches[1]).$($Matches[2]).$([int] $Matches[3] + 1)"

  # A newer version of the same files, and another build of it (another ProductCode). Not in the job's summary.
  $summary = $env:GITHUB_STEP_SUMMARY
  $env:GITHUB_STEP_SUMMARY = $null
  try {
    & (Join-Path $PSScriptRoot 'windows-msi.ps1') -Zip $Zip -Out (Join-Path $work 'next') -Version $next | Out-Host
    & (Join-Path $PSScriptRoot 'windows-msi.ps1') -Zip $Zip -Out (Join-Path $work 'rebuilt') -Version $next | Out-Host
  } finally {
    $env:GITHUB_STEP_SUMMARY = $summary
  }
  $nextMsi = Join-Path $work 'next\ask-reason-windows.msi'
  $rebuiltMsi = Join-Path $work 'rebuilt\ask-reason-windows.msi'

  Write-Host '## The MSI'
  Check 'it asks for no administrator rights (Word Count: elevated privileges not required)' `
    (((Get-WordCount $Msi) -band 8) -ne 0)

  Write-Host "## 1. Install ask-reason $version with the defaults"
  $rc = Invoke-Msiexec 'install' "/i `"$Msi`""
  Check 'msiexec /i exits 0' ($rc -eq 0) (Get-LogTail 'install')
  [void] (Test-Installed $version $defaultDir $true)
  $remembered = "$((Get-ItemProperty -LiteralPath $appKey -ErrorAction SilentlyContinue).InstallDir)"
  Check "the installer's registry key has the folder" ($remembered.TrimEnd('\') -eq $defaultDir) $remembered
  $shells = @(
    @('cmd.exe', '/d', '/c', 'ask-reason --version'),
    @('pwsh.exe', '-NoProfile', '-Command', 'ask-reason --version')
  )
  foreach ($shell in $shells) {
    $r = Invoke-Fresh $shell[0] $shell[1..($shell.Count - 1)]
    Check "a new $($shell[0]) runs ask-reason from PATH" ($r.Code -eq 0 -and $r.Out -eq "ask-reason $version") `
      "exit $($r.Code), out '$($r.Out)', err '$($r.Err)'"
  }
  $r = Invoke-Fresh 'where.exe' @('ask-reason')
  $first = ($r.Out -split "`r?`n")[0]
  Check 'where.exe finds the installed ask-reason.exe first' `
    ($r.Code -eq 0 -and $first -and [IO.Path]::GetFullPath($first) -eq (Join-Path $defaultDir 'ask-reason.exe')) `
    "exit $($r.Code), out '$($r.Out)'"

  Write-Host '## 2. Uninstall with the MSI'
  $rc = Invoke-Msiexec 'uninstall' "/x `"$Msi`""
  Check 'msiexec /x exits 0' ($rc -eq 0) (Get-LogTail 'uninstall')
  Test-Uninstalled $defaultDir

  Write-Host '## 3. Without PATH or Start Menu shortcut; change features and upgrade, the MSI deleted; uninstall by ProductCode'
  $download = Join-Path $work 'download'
  New-Item -ItemType Directory -Force -Path $download | Out-Null
  Copy-Item -LiteralPath $Msi -Destination $download
  $rc = Invoke-Msiexec 'install-core' "/i `"$(Join-Path $download 'ask-reason-windows.msi')`" ADDLOCAL=Core"
  Check 'msiexec /i ... ADDLOCAL=Core exits 0' ($rc -eq 0) (Get-LogTail 'install-core')
  $code = @(Test-Installed $version $defaultDir $false $false)[0].Code
  # What Installed apps' Modify does, without its window: msiexec /i <ProductCode>, the MSI file gone
  Remove-Item -Recurse -Force -LiteralPath $download
  $rc = Invoke-Msiexec 'add-path' "/i $code ADDLOCAL=PathExe"
  Check 'adding PathExe by ProductCode, the MSI deleted, exits 0' ($rc -eq 0) (Get-LogTail 'add-path')
  [void] (Test-Installed $version $defaultDir $true $false $code)
  $rc = Invoke-Msiexec 'add-shortcut' "/i $code ADDLOCAL=StartMenuShortcut"
  Check 'adding StartMenuShortcut by ProductCode, the MSI deleted, exits 0' ($rc -eq 0) (Get-LogTail 'add-shortcut')
  [void] (Test-Installed $version $defaultDir $true $true $code)
  $rc = Invoke-Msiexec 'remove-path-and-shortcut' "/i $code REMOVE=PathExe,StartMenuShortcut"
  Check 'removing PathExe and StartMenuShortcut by ProductCode exits 0' ($rc -eq 0) (Get-LogTail 'remove-path-and-shortcut')
  [void] (Test-Installed $version $defaultDir $false $false $code)
  $rc = Invoke-Msiexec 'upgrade-core' "/i `"$nextMsi`""
  Check "the MSI of $next upgrades it (exit 0)" ($rc -eq 0) (Get-LogTail 'upgrade-core')
  $code = @(Test-Installed $next $defaultDir $false $false)[0].Code   # the upgrade keeps PathExe & StartMenuShortcut left out
  $rc = Invoke-Msiexec 'uninstall-code' "/x $code"
  Check 'msiexec /x <ProductCode> exits 0' ($rc -eq 0) (Get-LogTail 'uninstall-code')
  Test-Uninstalled $defaultDir

  Write-Host '## 4. Another folder; upgrade; an older version; the same version'
  $rc = Invoke-Msiexec 'install-folder' "/i `"$Msi`" INSTALLFOLDER=`"$customDir`""
  Check 'msiexec /i ... INSTALLFOLDER=<a folder with a space> exits 0' ($rc -eq 0) (Get-LogTail 'install-folder')
  [void] (Test-Installed $version $customDir $true $true)
  Check 'the default folder is not made' (-not (Test-Path -LiteralPath $defaultDir))

  $rc = Invoke-Msiexec 'upgrade' "/i `"$nextMsi`""
  Check "the MSI of $next upgrades it (exit 0)" ($rc -eq 0) (Get-LogTail 'upgrade')
  $code = @(Test-Installed $next $customDir $true $true)[0].Code   # in the same folder, with PATH and shortcut
  Check 'the default folder is not made' (-not (Test-Path -LiteralPath $defaultDir))

  $rc = Invoke-Msiexec 'downgrade' "/i `"$Msi`""
  Check "the MSI of $version is refused while $next is installed (exit 1603)" ($rc -eq 1603) (Get-LogTail 'downgrade')
  Check 'its log says why' ((Read-Log 'downgrade').Contains('A newer version of ask-reason is installed'))
  [void] (Test-Installed $next $customDir $true $true $code)

  $rc = Invoke-Msiexec 'same-version' "/i `"$rebuiltMsi`""
  Check "another build of $next replaces the installed one (exit 0)" ($rc -eq 0) (Get-LogTail 'same-version')
  $products = @(Test-Installed $next $customDir $true $true)
  Check 'the product is the other build' ($products.Count -eq 1 -and $products[0].Code -ne $code)
  $code = $products[0].Code

  $rc = Invoke-Msiexec 'same-msi' "/i `"$rebuiltMsi`""
  Check 'the same MSI again exits 0' ($rc -eq 0) (Get-LogTail 'same-msi')
  [void] (Test-Installed $next $customDir $true $true $code)

  # The READMEs tell to uninstall before installing the same version again. Shown here, not checked, is what msiexec
  # does with the same MSI from another place once the first file is gone (as a script that downloads it each time),
  # alone and with the features named; checked is that the installed copy stays as it was.
  $moved = Join-Path $work 'moved\ask-reason-windows.msi'
  New-Item -ItemType Directory -Force -Path (Split-Path -Parent $moved) | Out-Null
  Move-Item -LiteralPath $rebuiltMsi -Destination $moved
  $rc = Invoke-Msiexec 'same-msi-moved' "/i `"$moved`""
  Write-Host "  (the same MSI from another place, the first file gone: exit $rc)"
  [void] (Test-Installed $next $customDir $true $true $code)
  $rc = Invoke-Msiexec 'same-msi-moved-features' "/i `"$moved`" ADDLOCAL=Core,PathExe,StartMenuShortcut"
  Write-Host "  (the same, with ADDLOCAL=Core,PathExe,StartMenuShortcut: exit $rc)"
  [void] (Test-Installed $next $customDir $true $true $code)

  $rc = Invoke-Msiexec 'uninstall-folder' "/x `"$moved`""
  Check 'msiexec /x exits 0' ($rc -eq 0) (Get-LogTail 'uninstall-folder')
  Test-Uninstalled $customDir
} finally {
  # Leave no product, and the user's PATH, rules and log as they were
  foreach ($p in @(Get-Products)) {
    Write-Host "cleanup: uninstalling $($p.Code)"
    Start-Process -FilePath msiexec.exe -ArgumentList "/x $($p.Code) /qn" -Wait -NoNewWindow
  }
  if ($null -ne $savedPath) {
    $envKey.SetValue('Path', $savedPath, $savedKind)
  } else {
    $envKey.DeleteValue('Path', $false)
  }
  $envKey.Close()
  foreach ($f in $made) { Remove-Item -Force -LiteralPath $f -ErrorAction SilentlyContinue }
  if ($stateDirMade -and (Test-Path -LiteralPath $stateDir) -and -not (Get-ChildItem -LiteralPath $stateDir -Force)) {
    Remove-Item -Force -LiteralPath $stateDir
  }
  Remove-Item -Recurse -Force -LiteralPath $work -ErrorAction SilentlyContinue
}

Write-Host ''
if ($script:failures) {
  Write-Host "$($script:failures) check(s) failed"
  exit 1
}
Write-Host 'all checks passed'
