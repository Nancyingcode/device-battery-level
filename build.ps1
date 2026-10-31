# Build helper: puts the MSVC toolset and Windows SDK on PATH/INCLUDE/LIB
# (link.exe is not on PATH on this machine), then runs cargo.
param(
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$Rest
)

$ErrorActionPreference = 'Stop'

$ws     = Split-Path -Parent $MyInvocation.MyCommand.Path
$vsRoot = 'C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools'
$msvc   = Get-ChildItem (Join-Path $vsRoot 'VC\Tools\MSVC') -Directory | Sort-Object Name -Descending | Select-Object -First 1
if (-not $msvc) { throw "MSVC toolset not found under $vsRoot" }
$sdkRoot = 'C:\Program Files (x86)\Windows Kits\10'
$sdkVer  = (Get-ChildItem (Join-Path $sdkRoot 'Lib') -Directory | Sort-Object Name -Descending | Select-Object -First 1).Name

$env:PATH    = "$($msvc.FullName)\bin\Hostx64\x64;$sdkRoot\bin\$sdkVer\x64;$env:USERPROFILE\.cargo\bin;$env:PATH"
$env:INCLUDE = "$($msvc.FullName)\include;$sdkRoot\Include\$sdkVer\ucrt;$sdkRoot\Include\$sdkVer\um;$sdkRoot\Include\$sdkVer\shared;$sdkRoot\Include\$sdkVer\winrt"
$env:LIB     = "$($msvc.FullName)\lib\x64;$sdkRoot\Lib\$sdkVer\ucrt\x64;$sdkRoot\Lib\$sdkVer\um\x64"

$cargoArgs = if ($Rest.Count -gt 0) { $Rest } else { @('build') }

Push-Location $ws
try {
    & cargo @cargoArgs
    exit $LASTEXITCODE
} finally {
    Pop-Location
}
