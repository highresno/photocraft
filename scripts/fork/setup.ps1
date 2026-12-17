# One-time setup of Magnus's PhotoCraft with its update button (fork tooling, see FORK.md).
#
#   irm https://raw.githubusercontent.com/highresno/photocraft/experimental/scripts/fork/setup.ps1 | iex
#
# Puts everything in %LOCALAPPDATA%\PhotoCraftHR (no admin): a checkout of the repository, the build
# cache, the installed build and the launcher. Builds once (about 10 minutes the first time), then
# adds "Imagine" to the Start menu and the desktop. Safe to run again: it rebuilds and
# refreshes the launcher, and keeps your channel and settings.
# Needs git and Rust (cargo). Works in Windows PowerShell 5.1.

$ErrorActionPreference = 'Stop'
$HrHome = Join-Path $env:LOCALAPPDATA 'PhotoCraftHR'
$Src = Join-Path $HrHome 'src'
$Repo = 'https://github.com/highresno/photocraft'
$Target = Join-Path $HrHome 'target'
$StatePath = Join-Path $HrHome 'state.json'

foreach ($tool in @('git', 'cargo')) {
  if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { throw "$tool is missing" }
}
New-Item -ItemType Directory -Force -Path $HrHome | Out-Null

# The channel to build: the installed one when set up before, else Experimental.
$Channel = 'experimental'
if (Test-Path $StatePath) {
  $old = Get-Content $StatePath -Raw | ConvertFrom-Json
  if ($old.installed.channel) { $Channel = $old.installed.channel }
}
$Branch = if ($Channel -eq 'stable') { 'main' } else { 'experimental' }

Write-Host "==> Getting the code ($Branch)"
if (-not (Test-Path (Join-Path $Src '.git'))) {
  git clone --quiet $Repo $Src
  if ($LASTEXITCODE -ne 0) { throw 'git clone failed' }
}
git -C $Src fetch --quiet origin $Branch
if ($LASTEXITCODE -ne 0) { throw 'git fetch failed' }
git -C $Src checkout --quiet --force "origin/$Branch"
if ($LASTEXITCODE -ne 0) { throw 'git checkout failed' }
$Sha = (git -C $Src rev-parse HEAD).Trim()

Write-Host "==> Building $($Sha.Substring(0,7)) (the first build takes about 10 minutes)"
$env:CARGO_TARGET_DIR = $Target
$env:PHOTOCRAFT_BUILD_SHA = $Sha
# The commit time (UTC), stamped in saved files as the build's date.
$env:PHOTOCRAFT_BUILD_DATE = [DateTimeOffset]::FromUnixTimeSeconds([int64](git -C $Src log -n 1 --format=%ct HEAD)).UtcDateTime.ToString('yyyy-MM-dd HH:mm')
Push-Location $Src
try {
  cargo build --profile hr -p photocraft -p photocraft-hr
  if ($LASTEXITCODE -ne 0) { throw 'the build failed' }
} finally { Pop-Location }

Write-Host '==> Installing'
$Built = Join-Path $Target 'hr'
$Current = Join-Path $HrHome 'app\current'
New-Item -ItemType Directory -Force -Path $Current | Out-Null
Copy-Item (Join-Path $Built 'photocraft.exe') $Current -Force
Copy-Item (Join-Path $Built 'photocraft-hr.exe') $HrHome -Force

if (Test-Path $StatePath) {
  $state = Get-Content $StatePath -Raw | ConvertFrom-Json
  $state.installed = [pscustomobject]@{ channel = $Channel; commit = $Sha }
} else {
  $state = [pscustomobject]@{
    installed = [pscustomobject]@{ channel = $Channel; commit = $Sha }
    previous = $null
    selected = $Channel
    auto_update = $false
    flagged = @()
    event = $null
  }
}
$json = $state | ConvertTo-Json -Depth 5
[System.IO.File]::WriteAllText($StatePath, $json, (New-Object System.Text.UTF8Encoding $false))

Write-Host '==> Adding shortcuts'
$shell = New-Object -ComObject WScript.Shell
$places = @([Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('Desktop'))
foreach ($dir in $places) {
  # The shortcut was called "PhotoCraft (Magnus)", then "Photo", before the app was renamed to Imagine.
  foreach ($oldName in @('PhotoCraft (Magnus).lnk', 'Photo.lnk')) {
    $old = Join-Path $dir $oldName
    if (Test-Path -LiteralPath $old) { Remove-Item -LiteralPath $old }
  }
  $lnk = $shell.CreateShortcut((Join-Path $dir 'Imagine.lnk'))
  $lnk.TargetPath = Join-Path $HrHome 'photocraft-hr.exe'
  $lnk.WorkingDirectory = $HrHome
  $lnk.IconLocation = (Join-Path $Current 'photocraft.exe') + ',0'
  $lnk.Description = 'Imagine, with its own update channels'
  $lnk.Save()
}

Write-Host ''
Write-Host "Ferdig. Start 'Imagine' fra startmenyen eller skrivebordet." -ForegroundColor Green
