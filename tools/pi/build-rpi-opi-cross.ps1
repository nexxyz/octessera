param(
  [string]$Target = "aarch64-unknown-linux-gnu",
  [string]$Profile = "release",
  [string]$BoardProfile = "raspberry-pi-zero-2w",
  [string]$OutDir = "target/pi-cross",
  [switch]$Profiling,
  [string]$Image = "octessera-pi-cross:latest"
)

$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "board-profile.ps1")
$boardSpec = Get-PiBoardProfileSpec $BoardProfile
$cargoFeature = if ($Profiling) {
  if ($OutDir -ceq "target/pi-cross") { $OutDir = "target/pi-cross-diagnostics/profiling" }
  "$($boardSpec.CargoFeature) profiling"
} else {
  $boardSpec.CargoFeature
}

function Get-WslDockerUserArguments {
  if (-not (Get-Command "wsl" -ErrorAction SilentlyContinue)) {
    throw "WSL2 is required for the Pi cross-build"
  }
  $check = "command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1"
  & wsl bash -lc $check
  if ($LASTEXITCODE -eq 0) { return @() }
  & wsl -u root bash -lc $check
  if ($LASTEXITCODE -eq 0) { return @("-u", "root") }
  throw "Docker is not available through WSL. Start Docker Desktop's WSL integration or the WSL Docker daemon."
}

function Convert-ToWslPath {
  param([string]$Path)
  $resolved = (Resolve-Path -LiteralPath $Path).Path
  if ($resolved -match "^([A-Za-z]):\\(.*)$") {
    $drive = $Matches[1].ToLowerInvariant()
    $rest = $Matches[2].Replace("\", "/")
    return "/mnt/$drive/$rest"
  }
  $escaped = $resolved.Replace("'", "'\''")
  (& wsl bash -lc "wslpath -a '$escaped'").Trim()
}

function Invoke-WslDockerBuild {
  param(
    [string]$RepoRoot,
    [string]$OutputDir
  )

  $wslUser = @(Get-WslDockerUserArguments)
  $repoWsl = Convert-ToWslPath $RepoRoot
  $repoPrefix = $RepoRoot.TrimEnd("\") + "\"
  if (-not $OutputDir.StartsWith($repoPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
    throw "OutDir must be inside the repository: $OutputDir"
  }
  $outputRelative = $OutputDir.Substring($repoPrefix.Length).Replace("\", "/")
  $outWsl = "/work/$outputRelative"
  $profileArg = $Profile.Replace("'", "'\''")
  $targetArg = $Target.Replace("'", "'\''")
  $boardProfileArg = $BoardProfile.Replace("'", "'\''")
  $imageArg = $Image.Replace("'", "'\''")
  $featureArg = $cargoFeature.Replace("'", "'\''")

  $script = "cd '$repoWsl' && TARGET='$targetArg' PROFILE='$profileArg' BOARD_PROFILE='$boardProfileArg' OUT_DIR='$outWsl' IMAGE='$imageArg' CARGO_FEATURE='$featureArg' bash ./tools/pi/build-pi-cross-wsl.sh"
  & wsl @wslUser bash -lc $script
  if ($LASTEXITCODE -ne 0) {
    throw "WSL Docker Pi cross-build failed with exit code $LASTEXITCODE"
  }
}

$RepoRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot "..\..")).Path
$sourceCommit = (& git -C $RepoRoot rev-parse HEAD 2>$null | Out-String).Trim().ToLowerInvariant()
if ($sourceCommit -notmatch '^[0-9a-f]{40}$') { throw "Could not resolve a full repository source commit for build metadata." }
$repositoryStatus = (& git -C $RepoRoot status --porcelain --untracked-files=all 2>$null | Out-String).Trim()
if ($LASTEXITCODE -ne 0) { throw "Could not inspect repository status before the authoritative Pi build." }
if (-not [string]::IsNullOrWhiteSpace($repositoryStatus)) { throw "Authoritative Pi builds require a clean repository; tracked or untracked source changes are present." }
$outputDir = if ([System.IO.Path]::IsPathRooted($OutDir)) { $OutDir } else { Join-Path $RepoRoot $OutDir }

Push-Location $RepoRoot
try {
  New-Item -ItemType Directory -Force -Path $outputDir | Out-Null
  Remove-Item -LiteralPath (Join-Path $outputDir "octessera-pi.metadata.json") -Force -ErrorAction SilentlyContinue
  Write-Output "Building octessera-pi with WSL Docker"
  Invoke-WslDockerBuild -RepoRoot $RepoRoot -OutputDir $outputDir

  $outputBinary = Join-Path $outputDir "octessera-pi"
  if (-not (Test-Path -LiteralPath $outputBinary)) {
    throw "Build finished but binary was not found at $outputBinary"
  }
  if ($BoardProfile -ceq $RaspberryPiZero2WProfileId) {
    Write-RaspberryBoardMetadata -Path (Join-Path $outputDir "octessera-pi.metadata.json") -SourceCommit $sourceCommit -BinaryPath $outputBinary
  }
  Write-Output $outputBinary
}
finally {
  Pop-Location
}
