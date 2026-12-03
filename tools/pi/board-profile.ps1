Set-StrictMode -Version Latest

$RaspberryPiZero2WProfileId = "raspberry-pi-zero-2w"
$OrangePiZero2WProfileId = "orange-pi-zero-2w"
$RaspberryPiZero2WSchemaVersion = 1
$RaspberryPiZero2WBinary = "octessera-pi"
$RaspberryPiZero2WArchitecture = "aarch64-unknown-linux-gnu"
$RaspberryPiZero2WCargoFeature = "hardware-raspberry-pi-zero-2w"
$OrangePiZero2WCargoFeature = "hardware-orange-pi-zero-2w"
$PiBinary = $RaspberryPiZero2WBinary
$PiArchitecture = $RaspberryPiZero2WArchitecture
$RaspberryBoardMetadataFields = @(
  "schema_version",
  "board_profile",
  "binary",
  "arch",
  "cargo_feature"
)

function Assert-PiSourceCommit {
  param([Parameter(Mandatory)][string]$SourceCommit)
  if ($SourceCommit -notmatch '^[0-9a-f]{40}$') {
    throw "Raspberry build metadata source_commit must be a full lowercase commit identity."
  }
}

function Get-RaspberryBinarySha256 {
  param([Parameter(Mandatory)][string]$BinaryPath)
  if (-not (Test-Path -LiteralPath $BinaryPath -PathType Leaf)) {
    throw "Raspberry build metadata binary was not found: $BinaryPath"
  }
  $hash = (Get-FileHash -LiteralPath $BinaryPath -Algorithm SHA256).Hash.ToLowerInvariant()
  if ($hash -notmatch '^[0-9a-f]{64}$') {
    throw "Raspberry build metadata binary SHA-256 is not canonical lowercase hex: $BinaryPath"
  }
  $hash
}

function Get-PiBoardProfileSpec {
  param([string]$BoardProfile)

  switch -CaseSensitive ($BoardProfile) {
    $RaspberryPiZero2WProfileId {
      return [pscustomobject][ordered]@{
        ProfileId = $RaspberryPiZero2WProfileId
        CargoFeature = $RaspberryPiZero2WCargoFeature
        Binary = $PiBinary
        Architecture = $PiArchitecture
      }
    }
    $OrangePiZero2WProfileId {
      return [pscustomobject][ordered]@{
        ProfileId = $OrangePiZero2WProfileId
        CargoFeature = $OrangePiZero2WCargoFeature
        Binary = $PiBinary
        Architecture = $PiArchitecture
      }
    }
    default {
      throw "Pi cross-build accepts only '$RaspberryPiZero2WProfileId' or '$OrangePiZero2WProfileId'; got '$BoardProfile'."
    }
  }
}

function Assert-PiBoardProfile {
  param([string]$BoardProfile)

  Get-PiBoardProfileSpec $BoardProfile | Out-Null
}

function Assert-RaspberryBoardProfile {
  param([string]$BoardProfile)

  if ($BoardProfile -ceq $OrangePiZero2WProfileId) {
    throw "Orange Pi profile '$OrangePiZero2WProfileId' is not supported by Raspberry Pi tooling; use the separate Armbian workflow."
  }
  if ($BoardProfile -cne $RaspberryPiZero2WProfileId) {
    throw "Raspberry Pi tooling accepts only '$RaspberryPiZero2WProfileId'; got '$BoardProfile'."
  }
}

function Assert-OctesseraServiceName {
  param([string]$Service)

  if ($Service -cne "octessera.service") {
    throw "Pi tooling supports only the managed service name octessera.service; got '$Service'."
  }
}

function New-RaspberryBoardMetadata {
  param(
    [string]$SourceCommit = "",
    [string]$BinaryPath = ""
  )
  if (-not [string]::IsNullOrWhiteSpace($SourceCommit)) { Assert-PiSourceCommit $SourceCommit }
  if ([string]::IsNullOrWhiteSpace($SourceCommit) -and -not [string]::IsNullOrWhiteSpace($BinaryPath)) {
    throw "Raspberry build metadata BinaryPath requires SourceCommit."
  }
  if (-not [string]::IsNullOrWhiteSpace($SourceCommit) -and [string]::IsNullOrWhiteSpace($BinaryPath)) {
    throw "Authoritative Raspberry build metadata requires BinaryPath."
  }
  $metadata = [ordered]@{
    schema_version = $RaspberryPiZero2WSchemaVersion
    board_profile = $RaspberryPiZero2WProfileId
    binary = $RaspberryPiZero2WBinary
    arch = $RaspberryPiZero2WArchitecture
    cargo_feature = $RaspberryPiZero2WCargoFeature
  }
  if (-not [string]::IsNullOrWhiteSpace($SourceCommit)) {
    $metadata.source_commit = $SourceCommit
    $metadata.binary_sha256 = Get-RaspberryBinarySha256 $BinaryPath
  }
  return [pscustomobject]$metadata
}

function Assert-JsonObjectFields {
  param(
    [object]$Metadata,
    [string[]]$Fields,
    [string]$Context
  )

  if ($null -eq $Metadata -or $Metadata -is [array] -or $Metadata -is [string] -or $Metadata -is [ValueType]) {
    throw "$Context must be a JSON object."
  }

  $properties = @($Metadata.PSObject.Properties)
  $propertyNames = @($properties | ForEach-Object { $_.Name })
  if ($propertyNames.Count -ne $Fields.Count) {
    throw "$Context must contain exactly: $($Fields -join ', ')."
  }
  foreach ($field in $Fields) {
    if (-not ($propertyNames -ccontains $field)) {
      throw "$Context is missing required field '$field'."
    }
  }
  foreach ($propertyName in $propertyNames) {
    if (-not ($Fields -ccontains $propertyName)) {
      throw "$Context contains unexpected field '$propertyName'."
    }
  }
}

function Assert-RaspberryBoardMetadata {
  param(
    [object]$Metadata,
    [string]$Context = "Raspberry board metadata"
  )

  $hasSourceCommit = $null -ne $Metadata.PSObject.Properties["source_commit"]
  $hasBinarySha256 = $null -ne $Metadata.PSObject.Properties["binary_sha256"]
  if ($hasSourceCommit -ne $hasBinarySha256) {
    throw "$Context authoritative fields source_commit and binary_sha256 must appear together."
  }
  $fields = if ($hasSourceCommit) { $RaspberryBoardMetadataFields + @("source_commit", "binary_sha256") } else { $RaspberryBoardMetadataFields }
  Assert-JsonObjectFields $Metadata $fields $Context
  if ($Metadata.schema_version -isnot [int] -and $Metadata.schema_version -isnot [long]) {
    throw "$Context schema_version must be integer $RaspberryPiZero2WSchemaVersion."
  }
  if ([long]$Metadata.schema_version -ne $RaspberryPiZero2WSchemaVersion) {
    throw "$Context schema_version must be $RaspberryPiZero2WSchemaVersion."
  }
  Assert-RaspberryBoardProfile ([string]$Metadata.board_profile)
  if ($Metadata.binary -isnot [string] -or $Metadata.binary -cne $RaspberryPiZero2WBinary) {
    throw "$Context binary must be $RaspberryPiZero2WBinary."
  }
  if ($Metadata.arch -isnot [string] -or $Metadata.arch -cne $RaspberryPiZero2WArchitecture) {
    throw "$Context arch must be $RaspberryPiZero2WArchitecture."
  }
  if ($Metadata.cargo_feature -isnot [string] -or $Metadata.cargo_feature -cne $RaspberryPiZero2WCargoFeature) {
    throw "$Context cargo_feature must be $RaspberryPiZero2WCargoFeature."
  }
  if ($hasSourceCommit) {
    if ($Metadata.source_commit -isnot [string]) { throw "$Context source_commit must be a string." }
    Assert-PiSourceCommit $Metadata.source_commit
    if ($Metadata.binary_sha256 -isnot [string] -or $Metadata.binary_sha256 -notmatch '^[0-9a-f]{64}$') { throw "$Context binary_sha256 must be 64 lowercase hexadecimal characters." }
  }
  $Metadata
}

function Write-RaspberryBoardMetadata {
  param(
    [string]$Path,
    [string]$Binary = "octessera-pi",
    [string]$CargoFeature = "hardware-raspberry-pi-zero-2w",
    [string]$SourceCommit = "",
    [string]$BinaryPath = ""
  )

  $metadata = New-RaspberryBoardMetadata -SourceCommit $SourceCommit -BinaryPath $BinaryPath
  $metadata.binary = $Binary
  $metadata.cargo_feature = $CargoFeature
  Assert-RaspberryBoardMetadata ([pscustomobject]$metadata) | Out-Null
  $json = Get-RaspberryBoardMetadataJson -SourceCommit $SourceCommit -BinaryPath $BinaryPath
  $encoding = New-Object System.Text.UTF8Encoding($false)
  [IO.File]::WriteAllText($Path, $json, $encoding)
}

function Get-RaspberryBoardMetadataJson {
  param(
    [string]$SourceCommit = "",
    [string]$BinaryPath = ""
  )
  $metadata = New-RaspberryBoardMetadata -SourceCommit $SourceCommit -BinaryPath $BinaryPath
  Assert-RaspberryBoardMetadata $metadata | Out-Null
  $json = '{"schema_version":1,"board_profile":"raspberry-pi-zero-2w","binary":"octessera-pi","arch":"aarch64-unknown-linux-gnu","cargo_feature":"hardware-raspberry-pi-zero-2w"'
  if (-not [string]::IsNullOrWhiteSpace($SourceCommit)) {
    $json += ',"source_commit":"' + $SourceCommit + '","binary_sha256":"' + $metadata.binary_sha256 + '"'
  }
  $json + '}'
}
