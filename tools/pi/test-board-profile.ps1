$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "board-profile.ps1")

Assert-RaspberryBoardProfile "raspberry-pi-zero-2w"
Assert-OctesseraServiceName "octessera.service"
foreach ($profileCase in @(
    [pscustomobject]@{
      Profile = "raspberry-pi-zero-2w"
      Feature = "hardware-raspberry-pi-zero-2w"
    },
    [pscustomobject]@{
      Profile = "orange-pi-zero-2w"
      Feature = "hardware-orange-pi-zero-2w"
    }
  )) {
  Assert-PiBoardProfile $profileCase.Profile
  $spec = Get-PiBoardProfileSpec $profileCase.Profile
  if ($spec.ProfileId -cne $profileCase.Profile -or $spec.CargoFeature -cne $profileCase.Feature -or $spec.Binary -cne "octessera-pi" -or $spec.Architecture -cne "aarch64-unknown-linux-gnu") {
    throw "Board profile mapping is incorrect for $($profileCase.Profile)"
  }
}
foreach ($value in @("opi-zero-2w", "unknown-board", "unsupported-board", "")) {
  $rejected = $false
  try {
    Assert-PiBoardProfile $value
  } catch {
    $rejected = $true
  }
  if (-not $rejected) {
    throw "Pi cross-build accepted non-canonical profile: $value"
  }
}
try {
  Assert-OctesseraServiceName "other.service"
  throw "Pi tooling accepted a non-default service name"
} catch {
  if ($_.Exception.Message -like "Pi tooling accepted*") {
    throw
  }
}
foreach ($value in @(
    "orange-pi-zero-2w",
    "opi-zero-2w",
    "unknown-board",
    "pi-zero-2w",
    "unsupported-board"
  )) {
  try {
    Assert-RaspberryBoardProfile $value
    throw "Raspberry tooling accepted non-canonical profile: $value"
  } catch {
    if ($_.Exception.Message -like "Raspberry tooling accepted*") {
      throw
    }
  }
}

$crossBuildScript = [IO.File]::ReadAllText((Join-Path $PSScriptRoot "build-rpi-opi-cross.ps1"))
$wslCrossBuildScript = [IO.File]::ReadAllText((Join-Path $PSScriptRoot "build-pi-cross-wsl.sh"))
if ($crossBuildScript -notmatch "--no-default-features --features") {
  throw "Pi PowerShell cross-build must disable default features before selecting a board feature."
}
if ($wslCrossBuildScript -notmatch "--no-default-features --features") {
  throw "Pi WSL cross-build must disable default features before selecting a board feature."
}
if ($crossBuildScript -match '(?m)& docker build .* \.\s*$') {
  throw "Pi PowerShell cross-build must not use the repository root as Docker build context."
}
if ($wslCrossBuildScript -match '(?m)docker build .* \.\s*$') {
  throw "Pi WSL cross-build must not use the repository root as Docker build context."
}
$statusCheckIndex = $crossBuildScript.IndexOf("status --porcelain --untracked-files=all", [StringComparison]::Ordinal)
$backendSwitchIndex = $crossBuildScript.IndexOf('switch ($selectedBackend)', [StringComparison]::Ordinal)
if ($statusCheckIndex -lt 0 -or $backendSwitchIndex -lt 0 -or $statusCheckIndex -gt $backendSwitchIndex -or $crossBuildScript.IndexOf("Authoritative Pi builds require a clean repository", [StringComparison]::Ordinal) -lt 0) {
  throw "Pi cross-builder must reject dirty source before starting an authoritative build."
}

$metadataPath = Join-Path ([IO.Path]::GetTempPath()) "octessera-board-profile-test.json"
$binaryPath = Join-Path ([IO.Path]::GetTempPath()) "octessera-board-profile-test.bin"
$utf8NoBom = New-Object System.Text.UTF8Encoding($false, $true)

function Write-TestJson {
  param([string]$Json)

  [IO.File]::WriteAllText($metadataPath, $Json, $utf8NoBom)
}

function Assert-Rejected {
  param(
    [scriptblock]$Action,
    [string]$Label
  )

  $rejected = $false
  try {
    & $Action
  } catch {
    $rejected = $true
  }
  if (-not $rejected) {
    throw "Expected metadata test case to be rejected: $Label"
  }
}

function Read-RaspberryBoardMetadata {
  param([string]$Path)

  if (-not (Test-Path -LiteralPath $Path)) {
    throw "Missing board metadata: $Path"
  }
  try {
    $metadata = [IO.File]::ReadAllText($Path) | ConvertFrom-Json
  } catch {
    throw "Raspberry board metadata '$Path' is not valid JSON."
  }
  Assert-RaspberryBoardMetadata $metadata "Raspberry board metadata '$Path'"
}

try {
  Write-RaspberryBoardMetadata $metadataPath
  $bytes = [IO.File]::ReadAllBytes($metadataPath)
  if ($bytes.Length -lt 3 -or $bytes[0] -eq 0xEF -or $bytes[1] -eq 0xBB -or $bytes[2] -eq 0xBF) {
    throw "Raspberry metadata must be BOM-less UTF-8"
  }
  $json = $utf8NoBom.GetString($bytes)
  $expectedJson = '{"schema_version":1,"board_profile":"raspberry-pi-zero-2w","binary":"octessera-pi","arch":"aarch64-unknown-linux-gnu","cargo_feature":"hardware-raspberry-pi-zero-2w"}'
  if ($json -cne $expectedJson) {
    throw "Raspberry metadata JSON is not the strict canonical byte representation"
  }
  Read-RaspberryBoardMetadata $metadataPath | Out-Null
  $sourceCommit = "a" * 40
  [IO.File]::WriteAllBytes($binaryPath, [byte[]](0x7F, 0x45, 0x4C, 0x46, 0x02, 0xB7, 0x00))
  Write-RaspberryBoardMetadata $metadataPath -SourceCommit $sourceCommit -BinaryPath $binaryPath
  Read-RaspberryBoardMetadata $metadataPath | Out-Null
  $authoritativeMetadataText = [IO.File]::ReadAllText($metadataPath)
  if ($authoritativeMetadataText -notmatch '"binary_sha256":"[0-9a-f]{64}"') { throw "Raspberry authoritative metadata omitted binary_sha256." }
  $missingBinaryHash = $authoritativeMetadataText -replace ',"binary_sha256":"[0-9a-f]{64}"', ''
  [IO.File]::WriteAllText($metadataPath, $missingBinaryHash, $utf8NoBom)
  Assert-Rejected { Read-RaspberryBoardMetadata $metadataPath | Out-Null } "missing Raspberry artifact hash"
  $malformedBinaryHash = $authoritativeMetadataText -replace '"binary_sha256":"[0-9a-f]{64}"', ('"binary_sha256":"' + ("g" * 64) + '"')
  [IO.File]::WriteAllText($metadataPath, $malformedBinaryHash, $utf8NoBom)
  Assert-Rejected { Read-RaspberryBoardMetadata $metadataPath | Out-Null } "malformed Raspberry artifact hash"
  Write-RaspberryBoardMetadata $metadataPath

  $validFields = [ordered]@{
    schema_version = 1
    board_profile = "raspberry-pi-zero-2w"
    binary = "octessera-pi"
    arch = "aarch64-unknown-linux-gnu"
    cargo_feature = "hardware-raspberry-pi-zero-2w"
  }
  foreach ($field in $validFields.Keys) {
    $missing = [ordered]@{}
    foreach ($name in $validFields.Keys) {
      if ($name -cne $field) {
        $missing[$name] = $validFields[$name]
      }
    }
    Write-TestJson ($missing | ConvertTo-Json -Compress)
    Assert-Rejected { Read-RaspberryBoardMetadata $metadataPath | Out-Null } "missing $field"
  }

  $invalidValues = [ordered]@{
    schema_version = 2
    board_profile = "orange-pi-zero-2w"
    binary = "other-binary"
    arch = "x86_64-unknown-linux-gnu"
    cargo_feature = "unsupported-feature"
  }
  foreach ($field in $invalidValues.Keys) {
    $invalid = [ordered]@{}
    foreach ($name in $validFields.Keys) {
      $invalid[$name] = if ($name -ceq $field) { $invalidValues[$name] } else { $validFields[$name] }
    }
    Write-TestJson ($invalid | ConvertTo-Json -Compress)
    Assert-Rejected { Read-RaspberryBoardMetadata $metadataPath | Out-Null } "invalid $field"
  }
  $invalidTypes = [ordered]@{
    schema_version = "1"
    board_profile = 1
    binary = 1
    arch = 1
    cargo_feature = 1
  }
  foreach ($field in $invalidTypes.Keys) {
    $invalid = [ordered]@{}
    foreach ($name in $validFields.Keys) {
      $invalid[$name] = if ($name -ceq $field) { $invalidTypes[$name] } else { $validFields[$name] }
    }
    Write-TestJson ($invalid | ConvertTo-Json -Compress)
    Assert-Rejected { Read-RaspberryBoardMetadata $metadataPath | Out-Null } "wrong type $field"
  }

  Write-TestJson '{"schema_version":"1","board_profile":"raspberry-pi-zero-2w","binary":"octessera-pi","arch":"aarch64-unknown-linux-gnu","cargo_feature":"hardware-raspberry-pi-zero-2w"}'
  Assert-Rejected { Read-RaspberryBoardMetadata $metadataPath | Out-Null } "schema_version string"
  Write-TestJson '{"schema_version":1,"board_profile":"raspberry-pi-zero-2w","binary":"octessera-pi","arch":"aarch64-unknown-linux-gnu","cargo_feature":"hardware-raspberry-pi-zero-2w","extra":true}'
  Assert-Rejected { Read-RaspberryBoardMetadata $metadataPath | Out-Null } "unexpected field"
  Write-TestJson '{"schema_version":1,"Schema_version":1,"board_profile":"raspberry-pi-zero-2w","binary":"octessera-pi","arch":"aarch64-unknown-linux-gnu","cargo_feature":"hardware-raspberry-pi-zero-2w"}'
  Assert-Rejected { Read-RaspberryBoardMetadata $metadataPath | Out-Null } "field name casing"
  foreach ($malformed in @("", "{", "null", "[]", "not-json")) {
    Write-TestJson $malformed
    Assert-Rejected { Read-RaspberryBoardMetadata $metadataPath | Out-Null } "malformed JSON '$malformed'"
  }

  [IO.File]::WriteAllBytes($metadataPath, [byte[]](0x7B, 0xFF, 0x7D))
  Assert-Rejected { Read-RaspberryBoardMetadata $metadataPath | Out-Null } "invalid UTF-8"
  Assert-Rejected { Write-RaspberryBoardMetadata $metadataPath -Binary "wrong" } "writer binary"
  Assert-Rejected { Write-RaspberryBoardMetadata $metadataPath -CargoFeature "unsupported-feature" } "writer cargo feature"
} finally {
  Remove-Item -LiteralPath $metadataPath, $binaryPath -Force -ErrorAction SilentlyContinue
}

Write-Output "PowerShell Raspberry board profile validation passed"
