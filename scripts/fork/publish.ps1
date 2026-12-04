<#
.SYNOPSIS
  Build PhotoCraft on this computer and publish it as an update (fork tooling, see FORK.md).

.DESCRIPTION
  No GitHub Actions: this machine builds, packages and uploads the release itself.

    .\scripts\fork\publish.ps1 -Channel experimental        # from the experimental branch: a prerelease
    .\scripts\fork\publish.ps1 -Channel main                # from the main branch: a normal release
    .\scripts\fork\publish.ps1 -Channel main -Notes "Fixed the crop tool"

  Version numbers: upstream's X.Y.Z becomes X.Y.(Z*1000 + n), one counter for both channels, so
  0.23.1 gives 0.23.1001, 0.23.1002, ... The newest build always has the highest number.

  Release notes: your -Notes text, then one line per commit on this branch since the previous
  release (first-parent only, so an upstream sync is one line). They are shown in the app before
  you install.

  Needs: Rust, the GitHub CLI signed in (gh auth login), and WiX v5 for the MSI:
    dotnet tool install --global wix --version 5.0.2
    wix extension add -g WixToolset.UI.wixext/5.0.2 WixToolset.Util.wixext/5.0.2
#>
param(
  [Parameter(Mandatory)] [ValidateSet('main', 'experimental')] [string] $Channel,
  [string] $Notes = '',
  [switch] $SkipBuild,
  [switch] $DryRun
)
$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
Set-Location $Root

function Need([string] $Cmd, [string] $Hint) {
  if (-not (Get-Command $Cmd -ErrorAction SilentlyContinue)) { throw "$Cmd is missing. $Hint" }
}
Need 'cargo' 'Install Rust from https://rustup.rs'

# ---- the right branch, committed and pushed ---------------------------------------------------
$Branch = (git rev-parse --abbrev-ref HEAD).Trim()
if ($Branch -ne $Channel) { throw "Channel $Channel is published from the '$Channel' branch; you are on '$Branch'." }
if (git status --porcelain --untracked-files=no) { throw 'Commit your changes first (git status shows uncommitted work).' }
git fetch origin --tags --quiet
$Sha = (git rev-parse HEAD).Trim()

# ---- version --------------------------------------------------------------------------------
$Core = $null; $inPkg = $false
foreach ($line in Get-Content (Join-Path $Root 'Cargo.toml')) {
  if ($line -match '^\s*\[') { $inPkg = ($line.Trim() -eq '[workspace.package]'); continue }
  if ($inPkg -and $line -match '^\s*version\s*=\s*"(\d+)\.(\d+)\.(\d+)') { $Core = @([int]$Matches[1], [int]$Matches[2], [int]$Matches[3]); break }
}
if (-not $Core) { throw 'could not read [workspace.package] version from Cargo.toml' }
$Low = $Core[2] * 1000
$N = 0
foreach ($t in git tag --list "v$($Core[0]).$($Core[1]).*") {
  if ($t -match "^v$($Core[0])\.$($Core[1])\.(\d+)$") {
    $p = [int]$Matches[1]
    if ($p -gt $Low -and $p -lt $Low + 1000) { $N = [Math]::Max($N, $p - $Low) }
  }
}
$Version = "$($Core[0]).$($Core[1]).$($Low + $N + 1)"
$Tag = "v$Version"
Write-Output "Publishing PhotoCraft $Version on the $Channel channel from $Branch ($($Sha.Substring(0,9)))"

# ---- release notes --------------------------------------------------------------------------
# The previous release this branch contains (any channel), else the upstream base.
$Prev = $null
foreach ($t in git tag --merged HEAD --sort=-creatordate --list 'v*') {
  if ($t -match '^v\d+\.\d+\.\d{4,}$') { $Prev = $t; break }
}
$Range = if ($Prev) { "$Prev..HEAD" } else { 'HEAD~20..HEAD' }
$Log = git log --first-parent --no-decorate --format='- %s' $Range
$Body = @()
if ($Notes) { $Body += $Notes; $Body += '' }
$Body += "Channel: $Channel"
$Body += ''
$Body += if ($Prev) { "Changes since ${Prev}:" } else { 'Recent changes:' }
$Body += $Log
$NotesFile = Join-Path $env:TEMP "photocraft-$Version-notes.md"
[IO.File]::WriteAllText($NotesFile, ($Body -join "`n"), (New-Object Text.UTF8Encoding $false))   # no BOM: Windows PowerShell's utf8 adds one, and it shows in the notes
Write-Output '---- release notes ----'
Get-Content $NotesFile
Write-Output '-----------------------'
if ($DryRun) { Write-Output 'Dry run: nothing pushed, built or published.'; return }

# The .NET tools folder (wix) is often missing from PATH in a fresh shell.
$dotnetTools = Join-Path $env:USERPROFILE '.dotnet\tools'
if ((Test-Path $dotnetTools) -and ($env:PATH -notlike "*$dotnetTools*")) { $env:PATH = "$env:PATH;$dotnetTools" }
Need 'gh' 'Install the GitHub CLI (winget install --id GitHub.cli) and run: gh auth login'
Need 'wix' 'Run: dotnet tool install --global wix --version 5.0.2 ; wix extension add -g WixToolset.UI.wixext/5.0.2 WixToolset.Util.wixext/5.0.2'
git push origin $Branch
if ($LASTEXITCODE -ne 0) { throw "git push failed" }

# ---- build and package ----------------------------------------------------------------------
$env:PHOTOCRAFT_OVERRIDE_VERSION = $Version   # what the app reports and compares
$env:PHOTOCRAFT_VERSION = $Version            # file names in packaging/windows/package.ps1
$env:PHOTOCRAFT_FORK_CHANNEL = $Channel       # which channel the build follows
$env:PHOTOCRAFT_BUILD_SHA = $Sha
$env:DIST = Join-Path $Root "dist\fork\$Version"
$pkgArgs = @{ Arch = 'x64' }   # a hashtable: array splatting passes '-Arch' as a value in Windows PowerShell
if ($SkipBuild) { $pkgArgs.SkipBuild = $true }
& (Join-Path $Root 'packaging\windows\package.ps1') @pkgArgs
if ($LASTEXITCODE -and $LASTEXITCODE -ne 0) { throw 'packaging failed' }
$Files = Get-ChildItem $env:DIST -File | Where-Object { $_.Name -notlike '*-symbols.zip' } | ForEach-Object { $_.FullName }
if (-not $Files) { throw "no packages in $env:DIST" }

# ---- tag and upload -------------------------------------------------------------------------
git tag -a $Tag -m "PhotoCraft $Version ($Channel)" $Sha
git push origin $Tag
if ($LASTEXITCODE -ne 0) { throw "could not push tag $Tag" }
$ghArgs = @('release', 'create', $Tag, '--repo', 'highresno/photocraft', '--title', "PhotoCraft $Version ($Channel)", '--notes-file', $NotesFile, '--verify-tag')
if ($Channel -eq 'experimental') { $ghArgs += '--prerelease' } else { $ghArgs += '--latest' }
gh @ghArgs @Files
if ($LASTEXITCODE -ne 0) { throw 'gh release create failed' }
Write-Output "Done: https://github.com/highresno/photocraft/releases/tag/$Tag"
