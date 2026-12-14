#Requires -Version 7
# Adapted from op-reason (.github/scripts/windows-dist.ps1).
#
# Makes the Windows release asset, ask-reason-windows.zip, and its SHA-256 file (the format of sha256sum, with a LF
# line end). The zip holds one folder, ask-reason-windows:
#
#   ask-reason.exe
#   SKILL.md, README.md, README.ja.md, CHANGELOG.md, LICENSE-MIT, LICENSE-APACHE
#
# The release workflow attaches the zip to the draft release; the pull request job (windows-exe.yml) runs the same
# script, so that this step is tested before a tag needs it. windows-msi.ps1 makes the MSI from this zip.
#
#   pwsh -File .github/scripts/windows-dist.ps1 -Exe crates\ask-reason-win\target\release\ask-reason.exe -Out dist
param(
  [Parameter(Mandatory)] [string] $Exe,
  [Parameter(Mandatory)] [string] $Out
)
$ErrorActionPreference = 'Stop'

$root = (Resolve-Path "$PSScriptRoot/../..").Path
$name = 'ask-reason-windows'
$top = @('skill/SKILL.md', 'README.md', 'README.ja.md', 'CHANGELOG.md', 'LICENSE-MIT', 'LICENSE-APACHE')

New-Item -ItemType Directory -Force -Path $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$stage = Join-Path $Out $name
if (Test-Path -LiteralPath $stage) { Remove-Item -Recurse -Force -LiteralPath $stage }
New-Item -ItemType Directory -Path $stage | Out-Null
Copy-Item -LiteralPath $Exe -Destination (Join-Path $stage 'ask-reason.exe')
foreach ($f in $top) { Copy-Item -LiteralPath (Join-Path $root $f) -Destination $stage }

$version = (& (Join-Path $stage 'ask-reason.exe') --version) -join "`n"
if ($LASTEXITCODE -ne 0 -or $version -notmatch '^ask-reason \d+\.\d+\.\d+$') {
  throw "ask-reason.exe --version: exit $LASTEXITCODE, '$version'"
}

$zip = Join-Path $Out "$name.zip"
if (Test-Path -LiteralPath $zip) { Remove-Item -Force -LiteralPath $zip }
Add-Type -AssemblyName System.IO.Compression.FileSystem
# includeBaseDirectory: the entries are ask-reason-windows/<file>, with / as the separator
[IO.Compression.ZipFile]::CreateFromDirectory($stage, $zip, [IO.Compression.CompressionLevel]::Optimal, $true)
Remove-Item -Recurse -Force -LiteralPath $stage

# What the zip must hold, and nothing else
$want = @(@('ask-reason.exe') + ($top | ForEach-Object { Split-Path -Leaf $_ })) |
  ForEach-Object { "$name/$_" } | Sort-Object
$archive = [IO.Compression.ZipFile]::OpenRead($zip)
try { $have = @($archive.Entries | ForEach-Object { $_.FullName }) | Sort-Object } finally { $archive.Dispose() }
if (Compare-Object $want $have) { throw "unexpected entries in ${name}.zip: $($have -join ', ')" }

$hash = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLower()
[IO.File]::WriteAllText("$zip.sha256", "$hash  $name.zip`n")
$lines = @("${name}.zip SHA-256: $hash ($version)", '', 'Entries:', '') + ($have | ForEach-Object { "- ``$_``" })
$lines -join "`n"
if ($env:GITHUB_STEP_SUMMARY) { $lines -join "`n" | Add-Content -Path $env:GITHUB_STEP_SUMMARY -Encoding utf8 }
