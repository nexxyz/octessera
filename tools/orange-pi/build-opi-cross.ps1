[CmdletBinding()]
param(
  [ValidateSet("octessera-pi")]
  [string]$Binary = "octessera-pi",
  [ValidateSet("release", "pi-dev", "dev")]
  [string]$Profile = "pi-dev",
  [ValidateSet("aarch64-unknown-linux-gnu")]
  [string]$Target = "aarch64-unknown-linux-gnu",
  [ValidatePattern("^[A-Za-z0-9][A-Za-z0-9._/:@-]{0,127}$")]
  [string]$Image = "rust:1.99.0-bookworm",
  [switch]$Profiling,
  [switch]$DryRun
)

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest
$Binary = $Binary.ToLowerInvariant()
$Profile = $Profile.ToLowerInvariant()
$Target = $Target.ToLowerInvariant()

$CargoRegistryVolume = "octessera-orange-pi-cargo-registry"
$CargoGitVolume = "octessera-orange-pi-cargo-git"
$RustupVolume = "octessera-orange-pi-rustup"
$CargoTargetRelativePath = "target/orange-cross-cargo"

function Convert-ToBashSingleQuoted {
  param([Parameter(Mandatory)][string]$Value)

  return "'" + $Value.Replace("'", "'\''") + "'"
}

function Resolve-RepositoryRoot {
  $root = Join-Path $PSScriptRoot "..\.."
  return (Resolve-Path -LiteralPath $root).Path.TrimEnd("\")
}

function Convert-ToWslPath {
  param(
    [Parameter(Mandatory)][string]$Path
  )

  $resolved = (Resolve-Path -LiteralPath $Path).Path
  if ($resolved -match "^([A-Za-z]):\\(.*)$") {
    $drive = $Matches[1].ToLowerInvariant()
    $rest = $Matches[2].Replace("\", "/")
    return "/mnt/$drive/$rest"
  }

  $quoted = Convert-ToBashSingleQuoted $resolved
  $converted = @(& wsl bash -lc "wslpath -a $quoted")
  if ($LASTEXITCODE -ne 0 -or $converted.Count -ne 1) {
    throw "Could not convert repository path to a WSL path: $resolved"
  }
  return ([string]$converted[0]).Trim()
}

function Get-WslDockerArguments {
  if (-not (Get-Command "wsl" -ErrorAction SilentlyContinue)) {
    throw "WSL is required; this builder does not use host Docker or native cross-compilers."
  }

  & wsl bash -lc "command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1" *> $null
  if ($LASTEXITCODE -eq 0) {
    return @("bash", "-lc")
  }

  & wsl -u root bash -lc "command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1" *> $null
  if ($LASTEXITCODE -eq 0) {
    return @("-u", "root", "bash", "-lc")
  }

  throw "Docker is not available through WSL. Start Docker Desktop's WSL integration or the WSL Docker daemon."
}

function Get-BuildSpec {
  param([bool]$SelectedProfiling = $false)

  if ($SelectedProfiling) {
    return [pscustomobject]@{
      Package = "octessera-pi"
      Feature = "hardware-orange-pi-zero-2w profiling"
    }
  }
  return [pscustomobject]@{
    Package = "octessera-pi"
    Feature = "hardware-orange-pi-zero-2w"
  }
}

function New-DockerShellCommand {
  param(
    [Parameter(Mandatory)][string]$RepositoryWslPath,
    [Parameter(Mandatory)][pscustomobject]$BuildSpec,
    [Parameter(Mandatory)][string]$SelectedOutputRelativePath
  )

  $targetQuoted = Convert-ToBashSingleQuoted $Target
  $profileQuoted = Convert-ToBashSingleQuoted $Profile
  $binaryQuoted = Convert-ToBashSingleQuoted $Binary
  $packageQuoted = Convert-ToBashSingleQuoted $BuildSpec.Package
  $featureQuoted = Convert-ToBashSingleQuoted $BuildSpec.Feature
  $outputQuoted = Convert-ToBashSingleQuoted "/work/$SelectedOutputRelativePath"
  $cargoTargetDirectory = "/work/$CargoTargetRelativePath"
  $cargoTargetQuoted = Convert-ToBashSingleQuoted $cargoTargetDirectory
  $artifactProfile = if ($Profile -eq "dev") { "debug" } else { $Profile }
  $sourceQuoted = Convert-ToBashSingleQuoted "$cargoTargetDirectory/$Target/$artifactProfile/$Binary"
  $innerScript = @"
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
export PATH=/usr/local/cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
export CARGO_TARGET_DIR=$cargoTargetQuoted
dpkg --add-architecture arm64
apt-get update
apt-get install -y --no-install-recommends \
  ca-certificates \
  gcc-aarch64-linux-gnu \
  binutils-aarch64-linux-gnu \
  lld \
  python3 \
  libc6-dev-arm64-cross \
  libasound2-dev:arm64 \
  pkg-config
rm -rf /var/lib/apt/lists/*
ln -sf ld.lld /usr/bin/aarch64-linux-gnu-ld.lld
rustup target add $targetQuoted
cargo build --target $targetQuoted --profile $profileQuoted --no-default-features -p $packageQuoted --bin $binaryQuoted --features $featureQuoted
test -f $sourceQuoted
mkdir -p $outputQuoted
cp -- $sourceQuoted '/work/$SelectedOutputRelativePath/$Binary'
aarch64-linux-gnu-readelf -h '/work/$SelectedOutputRelativePath/$Binary' | grep -Eq '^[[:space:]]*Class:[[:space:]]*ELF64[[:space:]]*$'
aarch64-linux-gnu-readelf -h '/work/$SelectedOutputRelativePath/$Binary' | grep -Eq '^[[:space:]]*Machine:[[:space:]]*AArch64[[:space:]]*$'
python3 tools/quality/check_a53_erratum_843419.py '/work/$SelectedOutputRelativePath/$Binary'
"@
  $innerScript = $innerScript -replace "`r`n", "`n"

  $dockerArguments = @(
    "docker"
    "run"
    "--rm"
    "-v"
    "$RepositoryWslPath`:/work"
    "-v"
    "$CargoRegistryVolume`:/usr/local/cargo/registry"
    "-v"
    "$CargoGitVolume`:/usr/local/cargo/git"
    "-v"
    "$RustupVolume`:/usr/local/rustup"
    "-w"
    "/work"
    "-e"
    "CARGO_HOME=/usr/local/cargo"
    "-e"
    "RUSTUP_HOME=/usr/local/rustup"
    "-e"
    "CARGO_TARGET_DIR=$cargoTargetDirectory"
    "-e"
    "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc"
    "-e"
    "PKG_CONFIG_ALLOW_CROSS=1"
    "-e"
    "PKG_CONFIG_PATH=/usr/lib/aarch64-linux-gnu/pkgconfig:/usr/share/pkgconfig"
    "-e"
    "PKG_CONFIG_LIBDIR=/usr/lib/aarch64-linux-gnu/pkgconfig:/usr/share/pkgconfig"
    $Image
    "bash"
    "-lc"
    $innerScript
  )

  return (($dockerArguments | ForEach-Object { Convert-ToBashSingleQuoted ([string]$_) }) -join " ")
}

function Get-OutputRelativePath {
  param([bool]$SelectedProfiling = $false)
  if ($SelectedProfiling) { return "target/orange-pi-cross-diagnostics/profiling" }
  return "target/orange-pi-cross"
}

$repositoryRoot = Resolve-RepositoryRoot
$buildSpec = Get-BuildSpec -SelectedProfiling:$Profiling
$selectedOutputRelativePath = Get-OutputRelativePath -SelectedProfiling:$Profiling
$outputDirectory = Join-Path $repositoryRoot $selectedOutputRelativePath.Replace("/", "\")
$outputBinary = Join-Path $outputDirectory $Binary
$repositoryWslPath = Convert-ToWslPath $repositoryRoot
$dockerCommand = New-DockerShellCommand -RepositoryWslPath $repositoryWslPath -BuildSpec $buildSpec -SelectedOutputRelativePath $selectedOutputRelativePath

if ($DryRun) {
  Write-Output "Dry run: no Docker container was started and no board connection is attempted."
  Write-Output "wsl bash -lc $dockerCommand"
  Write-Output "Output: $outputBinary"
  return
}

$wslArguments = Get-WslDockerArguments
New-Item -ItemType Directory -Force -Path $outputDirectory | Out-Null
$artifactReady = $false
try {
  Remove-Item -LiteralPath $outputBinary -Force -ErrorAction SilentlyContinue
  Write-Output "Building $Binary for Orange Pi ($Target, $Profile) with WSL Docker."
  & wsl @wslArguments $dockerCommand
  if ($LASTEXITCODE -ne 0) {
    throw "Orange Pi cross-build failed with exit code $LASTEXITCODE"
  }

  if (-not (Test-Path -LiteralPath $outputBinary -PathType Leaf)) {
    throw "Build finished without binary: $outputBinary"
  }
  if ((Get-Item -LiteralPath $outputBinary).Length -le 0) {
    throw "Build produced an empty binary: $outputBinary"
  }
  $artifactReady = $true
} finally {
  if (-not $artifactReady) {
    Remove-Item -LiteralPath $outputBinary -Force -ErrorAction SilentlyContinue
  }
}
Write-Output "Built ELF64 AArch64 binary: $outputBinary"
