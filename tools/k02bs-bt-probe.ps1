<#
  Probe the Bluetooth side of the XIBERIA K02BS for a readable battery value.

  Context: on the 2.4G receiver the headset pushes no battery report at all - a
  visible, overlapping ETW + HID listen window while rotating the ear-cup wheel
  and double-clicking the power key produced zero vendor reports. The Bluetooth
  link is the one path left that a host could read without knowing the vendor
  protocol, and only if Windows itself obtains the number.

  A DualSense controller, which does report battery, exposes no battery PnP
  property: all 69 of its properties lack any battery/charge/level key, and the
  candidate keys are unavailable. So the value most likely lives in the GATT
  Battery Service rather than in a device property. This script records what is
  actually visible after the headset is paired, so the choice between "read a
  property" and "write WinRT GATT bindings" rests on evidence.

  Read-only: enumerates devices and properties and writes a log. It never writes
  to the headset, and it never pairs or unpairs anything.

  Run unelevated:
    pwsh -NoProfile -ExecutionPolicy Bypass -File tools\\k02bs-bt-probe.ps1
#>
param(
    [string]$OutDir = '',
    [switch]$NoPause
)

$ErrorActionPreference = 'Continue'
$repo = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($OutDir)) { $OutDir = Join-Path $repo 'captures' }
if (-not (Test-Path -LiteralPath $OutDir)) { New-Item -ItemType Directory -Path $OutDir -Force | Out-Null }
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$log = Join-Path $OutDir ('bt-probe-' + $stamp + '.log')

function Say([string]$text) {
    $line = '[{0}] {1}' -f (Get-Date -Format 'HH:mm:ss'), $text
    Write-Host $line
    Add-Content -LiteralPath $log -Value $line -Encoding UTF8
}

Say ('log=' + $log)

Say '--- bluetooth services ---'
$services = @(Get-Service BthServ, BTAGService, BthAvctpSvc -ErrorAction SilentlyContinue)
if ($services.Count -eq 0) {
    Say '  no bluetooth service found'
} else {
    foreach ($svc in $services) { Say ('  ' + $svc.Name + ' = ' + $svc.Status + ' / ' + $svc.StartType) }
}

Say '--- bluetooth class devices (radios and enumerators) ---'
$radios = @(Get-PnpDevice -PresentOnly -Class Bluetooth -ErrorAction SilentlyContinue)
if ($radios.Count -eq 0) {
    Say '  none'
} else {
    foreach ($d in $radios) { Say ('  ' + $d.Status + '  ' + $d.FriendlyName + '  [' + $d.InstanceId + ']') }
}

Say '--- paired entries under BTHPORT ---'
$pairRoot = 'HKLM:\SYSTEM\CurrentControlSet\Services\BTHPORT\Parameters\Devices'
if (Test-Path -LiteralPath $pairRoot) {
    $subs = @(Get-ChildItem -LiteralPath $pairRoot -ErrorAction SilentlyContinue)
    Say ('  paired count=' + $subs.Count)
    foreach ($sub in $subs) {
        $raw = (Get-ItemProperty -LiteralPath $sub.PSPath -Name Name -ErrorAction SilentlyContinue).Name
        $text = ''
        if ($raw) {
            if ($raw -is [byte[]]) { $text = ($raw | ForEach-Object { [char]$_ }) -join '' }
            else { $text = [string]$raw }
        }
        Say ('  ' + $sub.PSChildName + '  name=[' + $text + ']')
    }
} else {
    Say '  no BTHPORT Devices key: nothing paired'
}

Say '--- BTHENUM / BTHLE nodes ---'
$btNodes = @(Get-PnpDevice -PresentOnly -ErrorAction SilentlyContinue | Where-Object {
    $_.InstanceId -like 'BTHENUM*' -or $_.InstanceId -like 'BTHLE*' -or $_.InstanceId -like 'BTH\\*'
})
Say ('  count=' + $btNodes.Count)
foreach ($node in $btNodes) {
    Say ('  ' + $node.Status + '  ' + $node.Class + '  ' + $node.FriendlyName + '  [' + $node.InstanceId + ']')
}

Say '--- battery-ish property keys on bluetooth nodes ---'
$hitCount = 0
foreach ($node in $btNodes) {
    $props = @(Get-PnpDeviceProperty -InstanceId $node.InstanceId -ErrorAction SilentlyContinue |
        Where-Object { $_.KeyName -match '(?i)batt|charge|level' })
    if ($props.Count -gt 0) {
        $hitCount++
        Say ('  == ' + $node.FriendlyName)
        foreach ($p in $props) { Say ('     ' + $p.KeyName + ' = ' + $p.Data) }
    }
}
if ($hitCount -eq 0) { Say '  no battery/charge/level key on any bluetooth node' }

Say '--- battery class nodes ---'
$battery = @(Get-PnpDevice -PresentOnly -Class Battery -ErrorAction SilentlyContinue)
if ($battery.Count -eq 0) {
    Say '  none'
} else {
    foreach ($b in $battery) { Say ('  ' + $b.Status + '  ' + $b.FriendlyName + '  [' + $b.InstanceId + ']') }
}

Say '--- nodes naming or identifying the headset ---'
$headsetNodes = @(Get-PnpDevice -ErrorAction SilentlyContinue | Where-Object {
    $_.FriendlyName -match 'K02BS|XIBERIA|西伯利亚' -or $_.InstanceId -match 'VID_10D6'
})
Say ('  count=' + $headsetNodes.Count)
foreach ($h in $headsetNodes) {
    Say ('  ' + $h.Status + '  ' + $h.Class + '  ' + $h.FriendlyName + '  [' + $h.InstanceId + ']')
}

Say '--- 2.4G side health (unchanged expectation: 7 nodes OK) ---'
$usb = @(Get-PnpDevice -PresentOnly -ErrorAction SilentlyContinue | Where-Object { $_.InstanceId -like '*VID_10D6&PID_4801*' })
Say ('  usb 10D6:4801 nodes=' + $usb.Count + ' not-ok=' + @($usb | Where-Object { $_.Status -ne 'OK' }).Count)
$endpoints = @(Get-PnpDevice -PresentOnly -Class AudioEndpoint -ErrorAction SilentlyContinue | Where-Object { $_.FriendlyName -match 'K02BS' })
Say ('  audio endpoints=' + $endpoints.Count)
foreach ($e in $endpoints) { Say ('    ' + $e.Status + '  ' + $e.FriendlyName) }

Say 'done'
Write-Host ''
Write-Host ('log: ' + $log) -ForegroundColor Green
if (-not $NoPause) { Read-Host '按回车关闭' | Out-Null }
exit 0
