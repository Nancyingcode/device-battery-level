<#
  Locate which USBPcap root hub carries the K02BS receiver (10d6:4801), then capture.

  USBPcapCMD does not need Npcap: it writes the .pcap itself, and tshark -r reads it
  back without wpcap.dll. Idle HID devices emit almost nothing, so detection relies
  on --inject-descriptors rather than on traffic volume.

  Run elevated if the \\.\USBPcapN control devices refuse access:
    Start-Process pwsh -Verb RunAs -ArgumentList '-NoProfile','-File','tools\probe-usbpcap.ps1'

  Nothing here writes to the headset; USBPcap only observes the bus.
#>
param(
    [int]$ProbeSeconds = 7,
    [int]$MaxDevices = 4,
    [string]$OutDir = ''
)

$ErrorActionPreference = 'Continue'
$repo = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($OutDir)) { $OutDir = Join-Path $repo 'captures' }
if (-not (Test-Path -LiteralPath $OutDir)) { New-Item -ItemType Directory -Path $OutDir -Force | Out-Null }

$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$log = Join-Path $OutDir ("probe-$stamp.log")

function Say([string]$text) {
    $line = "[{0}] {1}" -f (Get-Date -Format 'HH:mm:ss'), $text
    Write-Output $line
    Add-Content -LiteralPath $log -Value $line -Encoding UTF8
}

$cmd = 'C:\Program Files\USBPcap\USBPcapCMD.exe'
$tshark = 'C:\Program Files\Wireshark\tshark.exe'
Say "log=$log"
Say "USBPcapCMD=$(Test-Path -LiteralPath $cmd)  tshark=$(Test-Path -LiteralPath $tshark)"
if (-not (Test-Path -LiteralPath $cmd)) { Say 'USBPcapCMD missing: install USBPcap first'; exit 1 }

$svc = (sc.exe query USBPcap 2>&1 | Out-String) -replace '\s+', ' '
Say ("service: " + $svc.Trim())
if ($svc -match 'STOPPED') {
    Say 'service is stopped; trying to start it (needs admin)'
    sc.exe start USBPcap 2>&1 | ForEach-Object { Say ("sc start: " + $_) }
    Start-Sleep -Milliseconds 800
    $svc2 = (sc.exe query USBPcap 2>&1 | Out-String) -replace '\s+', ' '
    Say ("service after start: " + $svc2.Trim())
}

Say 'initialising USB 3.0 capture support (-I)'
try { & $cmd -I 2>&1 | ForEach-Object { Say ("init-hwids: " + $_) } } catch { Say ("init-hwids failed: " + $_.Exception.Message) }

$chosen = ''
for ($i = 1; $i -le $MaxDevices; $i++) {
    $dev = "\\.\USBPcap$i"
    $pcap = Join-Path $OutDir ("probe-usbpcap{0}-{1}.pcap" -f $i, $stamp)
    Say "--- $dev -> $pcap"
    $proc = $null
    try {
        $proc = Start-Process -FilePath $cmd `
            -ArgumentList @('-d', $dev, '-o', $pcap, '-s', '65535', '-A', '--inject-descriptors') `
            -PassThru -WindowStyle Hidden -ErrorAction Stop
    } catch {
        Say ("  start failed: " + $_.Exception.Message)
        continue
    }
    Start-Sleep -Seconds $ProbeSeconds
    if ($proc -and -not $proc.HasExited) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }
    Start-Sleep -Milliseconds 400
    if (-not (Test-Path -LiteralPath $pcap)) { Say '  no capture file (device unusable)'; continue }
    $size = (Get-Item -LiteralPath $pcap).Length
    Say ("  size=$size bytes")
    if ($size -le 0) { continue }
    if (-not (Test-Path -LiteralPath $tshark)) { continue }
    $hits = @(& $tshark -r $pcap -Y 'usb.idVendor == 0x10d6' -T fields -e frame.number 2>&1)
    Say ("  0x10D6 frames=$($hits.Count)")
    $desc = @(& $tshark -r $pcap -Y 'usb.idVendor == 0x10d6' -T fields -E separator=',' -e usb.idVendor -e usb.idProduct -e usb.bcdDevice 2>&1)
    if ($desc.Count -gt 0) { Say ("  descriptors: " + (($desc | Select-Object -First 4) -join ' | ')) }
    if ($hits.Count -gt 0 -and -not $chosen) {
        $chosen = $dev
        Say ("  >>> 10D6 lives on $dev")
        break
    }
}

if (-not $chosen) {
    Say 'no root hub showed 0x10D6 traffic or descriptors'
    Say 'next: plug the receiver directly into a rear mainboard USB port (skip the 05E3:0608 hub), reboot once, and rerun this script'
    Say "log=$log"
    exit 2
}

$pcap = Join-Path $OutDir ("k02bs-$stamp.pcap")
Say "--- capturing $ProbeSeconds s on $chosen -> $pcap"
$proc = Start-Process -FilePath $cmd `
    -ArgumentList @('-d', $chosen, '-o', $pcap, '-s', '65535', '-A', '--inject-descriptors') `
    -PassThru -WindowStyle Hidden
Start-Sleep -Seconds $ProbeSeconds
if ($proc -and -not $proc.HasExited) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }
Start-Sleep -Milliseconds 400

if (Test-Path -LiteralPath $pcap) {
    Say ("capture size=$((Get-Item -LiteralPath $pcap).Length) bytes")
    Say '--- all 0x10D6 frames ---'
    & $tshark -r $pcap -Y 'usb.idVendor == 0x10d6' -T fields -E separator=, -E quote=d `
        -e frame.number -e frame.time_relative -e usb.src -e usb.dst -e usb.transfer_type -e usb.endpoint_address -e usb.capdata 2>&1 |
        Select-Object -First 80 | ForEach-Object { Say $_ }
    Say '--- control transfers ---'
    & $tshark -r $pcap -Y 'usb.idVendor == 0x10d6 && usb.transfer_type == 0x02' -T fields -E separator=, -E quote=d `
        -e frame.number -e usb.setup.bRequest -e usb.setup.wValue -e usb.setup.wIndex -e usb.capdata 2>&1 |
        Select-Object -First 40 | ForEach-Object { Say $_ }
} else {
    Say 'capture file missing'
}
Say "log=$log"
Say "chosen device=$chosen"
