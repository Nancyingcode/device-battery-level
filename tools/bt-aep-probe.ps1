<#
  bt-aep-probe.ps1 (v2) - read-only evidence run for the K02BS Bluetooth battery.

  Windows displayed 50 % for the headset over Bluetooth, so some host-side
  channel already holds the number. This script records every candidate in one
  pass and never writes to the device:

    A    every AssociationEndpoint (AEP) with its default property bag
    A.2  the AEP the Bluetooth address selector returns
    A.3  candidate battery property names, validated one at a time
    B    the classic BluetoothDevice object and its AEP properties
    C    the LE side: GATT Battery Service 0x180F / characteristic 0x2A19
    D    device-interface nodes whose instance id carries the address

  v1 died on the FindAllAsync overloads that take property-hint arrays
  (Property key syntax error / Full text search is not supported) and on an
  unguarded null BluetoothClass. v2 passes only accepted arguments, guards every
  null, and validates optional property names one at a time so a single bad name
  cannot kill the sweep.

  Run under Windows PowerShell 5.1 - the WinRT projection needs powershell.exe:
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File tools\bt-aep-probe.ps1
#>
param(
    [string]$MacAddress = '50:C0:F0:1C:EF:AB',
    [string]$OutDir = ''
)

$ErrorActionPreference = 'Continue'
$repo = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($OutDir)) { $OutDir = Join-Path $repo 'captures' }
if (-not (Test-Path -LiteralPath $OutDir)) { New-Item -ItemType Directory -Path $OutDir -Force | Out-Null }
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$log = Join-Path $OutDir ('bt-aep-' + $stamp + '.log')

function Say([string]$text) {
    $line = '[{0}] {1}' -f (Get-Date -Format 'HH:mm:ss'), $text
    Write-Host $line
    Add-Content -LiteralPath $log -Value $line -Encoding UTF8
}

function Section([string]$title) {
    Say ''
    Say ('=== ' + $title + ' ===')
}

Say ('log=' + $log)
Say ('host: powershell ' + $PSVersionTable.PSVersion.ToString() + ' os ' + [Environment]::OSVersion.Version.ToString())

$clean = ($MacAddress -replace ':', '')
$clean = ($clean -replace '-', '')
$upper = $clean.ToUpperInvariant()
$address = [UInt64]::Parse($clean, [Globalization.NumberStyles]::HexNumber)
Say ('target: ' + $MacAddress + ' 0x' + $address.ToString('X12'))

Add-Type -AssemblyName System.Runtime.WindowsRuntime | Out-Null
$null = [Windows.Devices.Enumeration.DeviceInformation, Windows.Devices.Enumeration, ContentType = WindowsRuntime]
$null = [Windows.Devices.Enumeration.DeviceInformationKind, Windows.Devices.Enumeration, ContentType = WindowsRuntime]
$null = [Windows.Devices.Enumeration.DeviceInformationCollection, Windows.Devices.Enumeration, ContentType = WindowsRuntime]
$null = [Windows.Devices.Bluetooth.BluetoothDevice, Windows.Devices.Bluetooth, ContentType = WindowsRuntime]
$null = [Windows.Devices.Bluetooth.BluetoothLEDevice, Windows.Devices.Bluetooth, ContentType = WindowsRuntime]
$null = [Windows.Devices.Bluetooth.GenericAttributeProfile.GattDeviceService, Windows.Devices.Bluetooth, ContentType = WindowsRuntime]
$null = [Windows.Devices.Bluetooth.GenericAttributeProfile.GattDeviceServicesResult, Windows.Devices.Bluetooth, ContentType = WindowsRuntime]
$null = [Windows.Devices.Bluetooth.GenericAttributeProfile.GattCharacteristicsResult, Windows.Devices.Bluetooth, ContentType = WindowsRuntime]
$null = [Windows.Devices.Bluetooth.GenericAttributeProfile.GattReadResult, Windows.Devices.Bluetooth, ContentType = WindowsRuntime]

$asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
    $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and
    $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
})[0]
if ($null -eq $asTask) {
    Say 'FATAL: System.WindowsRuntimeSystemExtensions.AsTask(IAsyncOperation<T>) is missing'
    exit 1
}

function Await($operation, [Type]$resultType, [int]$timeoutMs = 30000) {
    if ($null -eq $operation) { throw 'async operation is null' }
    $task = $asTask.MakeGenericMethod($resultType).Invoke($null, @($operation))
    if (-not $task.Wait($timeoutMs)) { throw ('async call timed out after ' + $timeoutMs + ' ms') }
    return $task.Result
}

function DumpBag([string]$label, $bag) {
    Say ('  [' + $label + ']')
    if ($null -eq $bag) { Say '    (null)'; return }
    try { $keys = @($bag.Keys) } catch {
        Say ('    (not a property bag: ' + $_.Exception.GetType().Name + ')')
        return
    }
    if ($keys.Count -eq 0) { Say '    (empty)'; return }
    foreach ($key in $keys) {
        $text = '<unreadable>'
        try {
            $value = $bag[$key]
            if ($null -eq $value) { $text = '<null>' } else { $text = [string]$value }
        } catch { }
        Say ('    ' + $key + ' = ' + $text)
    }
}

function MatchesTarget([string]$name, [string]$id, $properties) {
    if ($name -match 'K02BS') { return $true }
    if ($id -and $id.ToUpperInvariant().Contains($upper)) { return $true }
    if ($null -ne $properties) {
        try {
            $raw = [string]$properties['System.Devices.Aep.DeviceAddress']
            if ($raw) {
                $flat = ($raw -replace ':', '')
                $flat = ($flat -replace '-', '')
                if ($flat.ToUpperInvariant().Contains($upper)) { return $true }
            }
        } catch { }
    }
    return $false
}

$headsetIds = New-Object System.Collections.ArrayList

Section 'A. every AssociationEndpoint with its default property bag'
try {
    $op = [Windows.Devices.Enumeration.DeviceInformation]::FindAllAsync([Windows.Devices.Enumeration.DeviceInformationKind]::AssociationEndpoint)
    $all = Await $op ([Windows.Devices.Enumeration.DeviceInformationCollection]) 45000
    Say ('  count=' + $all.Count)
    foreach ($device in $all) {
        $paired = '?'
        try { $paired = [string]$device.Pairing.IsPaired } catch { }
        $connected = '?'
        try { $connected = [string]$device.Properties['System.Devices.Aep.IsConnected'] } catch { }
        Say ('  -- ' + $device.Name + ' | ' + $device.Id)
        Say ('     kind=' + $device.Kind + ' enabled=' + $device.IsEnabled + ' paired=' + $paired + ' connected=' + $connected)
        DumpBag 'default properties' $device.Properties
        if (MatchesTarget $device.Name $device.Id $device.Properties) { [void]$headsetIds.Add($device.Id) }
    }
} catch {
    Say ('  AEP sweep failed: ' + $_.Exception.GetType().Name + ': ' + $_.Exception.Message)
}

Section 'A.2 address selector'
try {
    $selector = [Windows.Devices.Bluetooth.BluetoothDevice]::GetDeviceSelectorFromBluetoothAddress($address)
    Say ('  selector: ' + $selector)
    $op = [Windows.Devices.Enumeration.DeviceInformation]::FindAllAsync($selector)
    $found = Await $op ([Windows.Devices.Enumeration.DeviceInformationCollection]) 25000
    Say ('  matches=' + $found.Count)
    foreach ($device in $found) {
        Say ('  -- ' + $device.Name + ' | ' + $device.Id)
        DumpBag 'default properties' $device.Properties
        if (-not $headsetIds.Contains($device.Id)) { [void]$headsetIds.Add($device.Id) }
    }
} catch {
    Say ('  selector lookup failed: ' + $_.Exception.GetType().Name + ': ' + $_.Exception.Message)
}

Section 'A.3 candidate battery property names on the headset AEP'
$candidates = @(
    'System.Devices.Aep.BatteryLife',
    'System.Devices.BatteryLife',
    'System.Devices.Aep.Bluetooth.BatteryLife',
    'System.Devices.Aep.BatteryPercentage',
    'System.Devices.BatteryPercentage',
    'System.Devices.Aep.IsConnected',
    'System.Devices.Aep.DeviceAddress',
    'System.Devices.Aep.Category',
    'System.Devices.Aep.DeviceCategory',
    'System.Devices.Aep.ContainerId'
)
Say ('  headset AEP ids=' + $headsetIds.Count)
foreach ($id in $headsetIds) {
    Say ('  id ' + $id)
    foreach ($name in $candidates) {
        try {
            $op = [Windows.Devices.Enumeration.DeviceInformation]::CreateFromIdAsync($id, [string[]]@($name), [Windows.Devices.Enumeration.DeviceInformationKind]::AssociationEndpoint)
            $info = Await $op ([Windows.Devices.Enumeration.DeviceInformation]) 15000
            $text = '<null>'
            try { $value = $info.Properties[$name]; if ($null -ne $value) { $text = [string]$value } } catch { }
            Say ('    accepted ' + $name + ' = ' + $text)
        } catch {
            Say ('    rejected ' + $name + ' (' + $_.Exception.GetType().Name + ')')
        }
    }
}

Section 'B. classic BluetoothDevice'
try {
    $op = [Windows.Devices.Bluetooth.BluetoothDevice]::FromBluetoothAddressAsync($address)
    $classic = Await $op ([Windows.Devices.Bluetooth.BluetoothDevice]) 20000
    if ($null -eq $classic) {
        Say '  null: not paired, or the classic link is unreachable right now'
    } else {
        $topic = ''
        try { $topic = [string]$classic.Name } catch { }
        $status = ''
        try { $status = [string]$classic.ConnectionStatus } catch { }
        $classText = ''
        try { if ($null -ne $classic.Class) { $classText = '0x' + $classic.Class.ClassOfDevice.ToString('X6') } } catch { }
        Say ('  name=' + $topic + ' connection=' + $status + ' class=' + $classText)
        Say ('  DeviceId=' + $classic.DeviceId)
        try {
            $op = [Windows.Devices.Enumeration.DeviceInformation]::CreateFromIdAsync($classic.DeviceId)
            $info = Await $op ([Windows.Devices.Enumeration.DeviceInformation]) 20000
            if ($null -eq $info) { Say '  CreateFromIdAsync returned null' } else { DumpBag 'AEP properties' $info.Properties }
        } catch {
            Say ('  CreateFromIdAsync failed: ' + $_.Exception.GetType().Name + ': ' + $_.Exception.Message)
        }
    }
} catch {
    Say ('  classic lookup failed: ' + $_.Exception.GetType().Name + ': ' + $_.Exception.Message)
}

Section 'C. LE side and GATT 0x180F / 0x2A19'
$batteryServiceUuid = [Guid]'0000180f-0000-1000-8000-00805f9b34fb'
$batteryLevelUuid = [Guid]'00002a19-0000-1000-8000-00805f9b34fb'
try {
    $op = [Windows.Devices.Bluetooth.BluetoothLEDevice]::FromBluetoothAddressAsync($address)
    $le = Await $op ([Windows.Devices.Bluetooth.BluetoothLEDevice]) 25000
    if ($null -eq $le) {
        Say '  null: this address has no LE identity (classic-only headset, or out of range)'
    } else {
        Say ('  name=' + $le.Name + ' connection=' + $le.ConnectionStatus)
        $op = $le.GetGattServicesAsync()
        $services = Await $op ([Windows.Devices.Bluetooth.GenericAttributeProfile.GattDeviceServicesResult]) 30000
        Say ('  services status=' + $services.Status + ' count=' + $services.Services.Count)
        foreach ($service in $services.Services) {
            Say ('    service ' + $service.Uuid)
            if ($service.Uuid -ne $batteryServiceUuid) { continue }
            $op = $service.GetCharacteristicsAsync()
            $chars = Await $op ([Windows.Devices.Bluetooth.GenericAttributeProfile.GattCharacteristicsResult]) 30000
            Say ('      characteristics status=' + $chars.Status + ' count=' + $chars.Characteristics.Count)
            foreach ($ch in $chars.Characteristics) {
                Say ('      char ' + $ch.Uuid + ' props=' + [string]$ch.CharacteristicProperties)
                if ($ch.Uuid -ne $batteryLevelUuid) { continue }
                $op = $ch.ReadValueAsync()
                $read = Await $op ([Windows.Devices.Bluetooth.GenericAttributeProfile.GattReadResult]) 20000
                $hex = '<none>'
                try {
                    $bytes = [System.Runtime.InteropServices.WindowsRuntime.WindowsRuntimeBufferExtensions]::ToArray($read.Value)
                    $hex = (($bytes | ForEach-Object { $_.ToString('X2') }) -join ' ')
                } catch { $hex = '<unreadable>' }
                Say ('      read status=' + $read.Status + ' bytes=' + $hex)
            }
        }
    }
} catch {
    Say ('  LE/GATT lookup failed: ' + $_.Exception.GetType().Name + ': ' + $_.Exception.Message)
}

Section 'D. device-interface nodes naming the address'
try {
    $op = [Windows.Devices.Enumeration.DeviceInformation]::FindAllAsync([Windows.Devices.Enumeration.DeviceInformationKind]::DeviceInterface)
    $ifaces = Await $op ([Windows.Devices.Enumeration.DeviceInformationCollection]) 45000
    Say ('  count=' + $ifaces.Count)
    foreach ($device in $ifaces) {
        $idUpper = $device.Id.ToUpperInvariant()
        if (-not ($idUpper.Contains($upper) -or $device.Name -match 'K02BS')) { continue }
        Say ('  -- ' + $device.Name + ' | ' + $device.Id)
        DumpBag 'default properties' $device.Properties
    }
} catch {
    Say ('  interface sweep failed: ' + $_.Exception.GetType().Name + ': ' + $_.Exception.Message)
}

Say ''
Say 'note: an empty property bag on a headset that is not connected over Bluetooth is expected;'
Say '      switch the headset to Bluetooth mode and rerun before drawing conclusions.'
Say 'done'
Write-Host ''
Write-Host ('log: ' + $log) -ForegroundColor Green
exit 0
