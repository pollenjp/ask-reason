#Requires -Version 7
# Adapted from op-reason (.github/scripts/windows-msi.ps1).
#
# Makes the Windows installer, ask-reason-windows.msi, and its SHA-256 file (the format of sha256sum, with a LF line
# end) from ask-reason-windows.zip (.github/scripts/windows-dist.ps1). The MSI installs the files of the zip, which
# installer/windows/ask-reason.wxs lists: the script stops when the two differ. Its license page shows LICENSE-MIT and
# LICENSE-APACHE. It uses WiX Toolset v3 (candle.exe and light.exe), which GitHub's Windows runners have.
#
# The release workflow attaches the MSI to the draft release; the pull request job (windows-exe.yml) runs the same
# script, and .github/scripts/windows-msi-tests.ps1 installs, upgrades and uninstalls what it makes.
#
#   pwsh -File .github/scripts/windows-msi.ps1 -Zip dist\ask-reason-windows.zip -Out dist
#
# The MSI has the version that ask-reason.exe prints. -Version gives it another one (X.Y.Z): the tests make newer MSIs
# of the same files with it.
param(
  [Parameter(Mandatory)] [string] $Zip,
  [Parameter(Mandatory)] [string] $Out,
  [string] $Version = ''
)
$ErrorActionPreference = 'Stop'

$root = (Resolve-Path "$PSScriptRoot/../..").Path
$name = 'ask-reason-windows'
$wxs = Join-Path $root 'installer/windows/ask-reason.wxs'
$icon = Join-Path $root 'crates/ask-reason-win/assets/icon.ico'
if (-not (Test-Path -LiteralPath $icon)) { throw "application icon not found: $icon" }

# The folder of candle.exe and light.exe: WIX (which WiX's own installer sets), WiX 3.14's usual place, or PATH
function Find-WixBin {
  $dirs = @()
  if ($env:WIX) { $dirs += Join-Path $env:WIX 'bin' }
  if (${env:ProgramFiles(x86)}) { $dirs += Join-Path ${env:ProgramFiles(x86)} 'WiX Toolset v3.14\bin' }
  $found = Get-Command candle.exe -ErrorAction SilentlyContinue
  if ($found) { $dirs += Split-Path -Parent $found.Source }
  foreach ($dir in $dirs) {
    $tools = @((Join-Path $dir 'candle.exe'), (Join-Path $dir 'light.exe'))
    if (-not ($tools | Where-Object { -not (Test-Path -LiteralPath $_) })) { return $dir }
  }
  throw "WiX Toolset v3 (candle.exe and light.exe) not found in: $($dirs -join ', ')"
}

# One line of plain text as an RTF paragraph: \, { and } escaped, a tab as \tab, other characters past ASCII as \uN?
function ConvertTo-RtfParagraph([string] $Line) {
  $sb = [Text.StringBuilder]::new()
  foreach ($c in $Line.ToCharArray()) {
    $code = [int] $c
    if ($c -eq [char] '\' -or $c -eq [char] '{' -or $c -eq [char] '}') {
      [void] $sb.Append('\').Append($c)
    } elseif ($code -eq 9) {
      [void] $sb.Append('\tab ')
    } elseif ($code -lt 32) {
      continue
    } elseif ($code -lt 128) {
      [void] $sb.Append($c)
    } else {
      # RTF's \u takes a signed 16-bit number; ? is what a reader without Unicode shows
      [void] $sb.Append('\u').Append($(if ($code -gt 32767) { $code - 65536 } else { $code })).Append('?')
    }
  }
  [void] $sb.Append('\par')
  $sb.ToString()
}

New-Item -ItemType Directory -Force -Path $Out | Out-Null
$Out = (Resolve-Path -LiteralPath $Out).Path
$work = Join-Path $Out "$name-msi-work"
if (Test-Path -LiteralPath $work) { Remove-Item -Recurse -Force -LiteralPath $work }
New-Item -ItemType Directory -Path $work | Out-Null

try {
  # The zip holds one folder, ask-reason-windows, of files only
  Add-Type -AssemblyName System.IO.Compression.FileSystem
  $unpacked = Join-Path $work 'zip'
  [IO.Compression.ZipFile]::ExtractToDirectory((Resolve-Path -LiteralPath $Zip).Path, $unpacked)
  $top = @(Get-ChildItem -LiteralPath $unpacked -Force)
  if ($top.Count -ne 1 -or $top[0].Name -cne $name -or -not $top[0].PSIsContainer) {
    throw "$Zip must hold one folder, $name, and holds: $($top.Name -join ', ')"
  }
  $stage = $top[0].FullName
  $inZip = @(Get-ChildItem -LiteralPath $stage -Force | ForEach-Object {
      if ($_.PSIsContainer) { throw "$Zip has a folder in $name ($($_.Name)), which the MSI would not install" }
      $_.Name
    }) | Sort-Object

  # The files of the .wxs: $(var.StageDir)\<name>, one folder like the zip's
  [xml] $source = Get-Content -LiteralPath $wxs -Raw
  $ns = [Xml.XmlNamespaceManager]::new($source.NameTable)
  $ns.AddNamespace('w', 'http://schemas.microsoft.com/wix/2006/wi')
  $inMsi = @($source.SelectNodes('//w:File', $ns) | ForEach-Object {
      if (-not ($_.Source -match '^\$\(var\.StageDir\)\\([^\\]+)$')) { throw "unexpected File Source '$($_.Source)' in $wxs" }
      $Matches[1]
    }) | Sort-Object
  if (Compare-Object -CaseSensitive $inZip $inMsi) {
    throw "the files of $Zip ($($inZip -join ', ')) differ from those of $wxs ($($inMsi -join ', '))"
  }

  # The name matters: called as ask-reason.exe, --version prints the version
  $printed = (& (Join-Path $stage 'ask-reason.exe') --version) -join "`n"
  if ($LASTEXITCODE -ne 0 -or -not ($printed -match '^ask-reason (\d+\.\d+\.\d+)$')) {
    throw "ask-reason.exe --version: exit $LASTEXITCODE, '$printed'"
  }
  $exeVersion = $Matches[1]
  if (-not $Version) { $Version = $exeVersion }
  # An MSI's version: major and minor up to 255, the third part up to 65535 (Windows Installer ignores a fourth)
  if (-not ($Version -match '^(\d{1,3})\.(\d{1,3})\.(\d{1,5})$') -or
    [int] $Matches[1] -gt 255 -or [int] $Matches[2] -gt 255 -or [int] $Matches[3] -gt 65535) {
    throw "-Version must be X.Y.Z with X and Y up to 255 and Z up to 65535, not '$Version'"
  }

  # The license page: what the README's License section says, then the two license files
  $rtf = Join-Path $work 'license.rtf'
  $lines = @(
    ('ask-reason is licensed under the MIT License or the Apache License, Version 2.0, at your choice: ' +
      'LICENSE-MIT and LICENSE-APACHE below.')
    ''
    '==== LICENSE-MIT ===='
    ''
  ) + @(Get-Content -LiteralPath (Join-Path $stage 'LICENSE-MIT')) + @(
    ''
    '==== LICENSE-APACHE ===='
    ''
  ) + @(Get-Content -LiteralPath (Join-Path $stage 'LICENSE-APACHE'))
  $head = @(
    '{\rtf1\ansi\ansicpg1252\deff0\nouicompat\deflang1033{\fonttbl{\f0\fnil\fcharset0 Segoe UI;}}'
    '\viewkind4\uc1\pard\f0\fs18 '
  )
  $text = $head + @($lines | ForEach-Object { ConvertTo-RtfParagraph $_ }) + @('}')
  [IO.File]::WriteAllText($rtf, ($text -join "`r`n") + "`r`n", [Text.Encoding]::ASCII)

  $bin = Find-WixBin
  $obj = Join-Path $work 'ask-reason.wixobj'
  $msi = Join-Path $Out "$name.msi"
  if (Test-Path -LiteralPath $msi) { Remove-Item -Force -LiteralPath $msi }
  $defines = @("-dVersion=$Version", "-dStageDir=$stage", "-dLicenseRtf=$rtf", "-dIconFile=$icon")
  & (Join-Path $bin 'candle.exe') -nologo -wx -arch x64 @defines -out $obj $wxs
  if ($LASTEXITCODE -ne 0) { throw "candle.exe exited with $LASTEXITCODE" }
  # -wx: a warning fails the build, but for two that are meant: ICE61 warns of AllowSameVersionUpgrades (see the .wxs),
  # ICE91 of files in a folder of the user's that does not follow ALLUSERS (the MSI is per-user only)
  & (Join-Path $bin 'light.exe') -nologo -wx -ext WixUIExtension -sice:ICE61 -sice:ICE91 -spdb -out $msi $obj
  if ($LASTEXITCODE -ne 0) { throw "light.exe exited with $LASTEXITCODE" }

  $hash = (Get-FileHash -LiteralPath $msi -Algorithm SHA256).Hash.ToLower()
  [IO.File]::WriteAllText("$msi.sha256", "$hash  $name.msi`n")
  $summary = @("${name}.msi SHA-256: $hash (version $Version, ask-reason $exeVersion)", '', 'Files:', '') +
    @($inMsi | ForEach-Object { "- ``$_``" })
  $summary -join "`n"
  if ($env:GITHUB_STEP_SUMMARY) {
    ($summary + '') -join "`n" | Add-Content -Path $env:GITHUB_STEP_SUMMARY -Encoding utf8
  }
} finally {
  Remove-Item -Recurse -Force -LiteralPath $work -ErrorAction SilentlyContinue
}
