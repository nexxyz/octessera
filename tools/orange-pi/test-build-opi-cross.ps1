$ErrorActionPreference = "Stop"

$buildScript = Join-Path $PSScriptRoot "build-opi-cross.ps1"
$source = [IO.File]::ReadAllText($buildScript)

if ($source -match "(?i)\b(ssh|scp|rsync)\b") {
  throw "Orange cross-builder must not contain board transport commands"
}
function Invoke-DryRun {
  param([hashtable]$Parameters)

  $output = @(& $buildScript @Parameters -DryRun 2>&1)
  return ($output | ForEach-Object { [string]$_ }) -join "`n"
}

$default = Invoke-DryRun @{}
foreach ($expected in @(
    "no Docker container was started",
    "target/orange-pi-cross/octessera-pi",
    "--profile.*release",
    "-p.*octessera-pi",
    "--features.*hardware-orange-pi-zero-2w",
    "check_a53_erratum_843419.py"
  )) {
  if ($default -notmatch $expected) {
    throw "Default Orange cross-builder dry run is missing: $expected"
  }
}

$candidate = Invoke-DryRun @{ Binary = "octessera-pi"; Profile = "release" }
$profiling = Invoke-DryRun @{ Binary = "octessera-pi"; Profile = "release"; Profiling = $true }
foreach ($expected in @(
    "target/orange-pi-cross-diagnostics/profiling/octessera-pi",
    "--features.*hardware-orange-pi-zero-2w profiling",
    "--no-default-features"
  )) {
  if ($profiling -notmatch $expected) {
    throw "Orange profiling dry run is missing: $expected"
  }
}
if ($profiling -match "target/orange-pi-cross/octessera-pi") {
  throw "Orange profiling build selected the production candidate output path."
}
foreach ($expected in @(
    "target/orange-pi-cross/octessera-pi",
    "-p.*octessera-pi",
    "--features.*hardware-orange-pi-zero-2w",
    "--no-default-features"
  )) {
  if ($candidate -notmatch $expected) {
    throw "Orange runtime-candidate dry run is missing: $expected"
  }
}
$dev = Invoke-DryRun @{ Profile = "dev" }
if ($dev -notmatch "/work/target/orange-cross-cargo/aarch64-unknown-linux-gnu/debug/octessera-pi") {
  throw "Dev profile dry run did not use Cargo's debug artifact directory"
}

foreach ($dryRun in @($default, $candidate, $profiling, $dev)) {
  if ($dryRun -match "target/release" -or $dryRun -notmatch "/work/target/orange-cross-cargo/aarch64-unknown-linux-gnu") {
    throw "Orange cross-builder dry run used a shared release target or omitted the dedicated Cargo target directory."
  }
}
if ($default -notmatch "CARGO_TARGET_DIR=/work/target/orange-cross-cargo") {
  throw "Orange cross-builder dry run did not export the dedicated Cargo target directory."
}
if ($default -notmatch "'/work/target/orange-cross-cargo/aarch64-unknown-linux-gnu/release/octessera-pi'" -or $default -notmatch "'/work/target/orange-pi-cross/octessera-pi'") {
  throw "Orange cross-builder did not keep source and output paths quoted and canonical."
}

foreach ($parameters in @(
    @{ Profile = "release;touch" },
    @{ Image = "rust:bookworm;touch" },
    @{ Target = "x86_64-unknown-linux-gnu" }
  )) {
  $rejected = $false
  try {
    Invoke-DryRun $parameters | Out-Null
  } catch {
    $rejected = $true
  }
  if (-not $rejected) {
    throw "Orange cross-builder accepted unsafe or unsupported arguments: $($parameters | ConvertTo-Json -Compress)"
  }
}

Write-Output "Orange Pi cross-builder host and dry-run tests passed"
