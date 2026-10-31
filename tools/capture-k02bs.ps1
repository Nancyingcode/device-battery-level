<#
  K02BS 抓包脚本：自动挑选挂着 0x10D6 的 USBPcap 接口，抓指定秒数并打印报文。

  用法：
    pwsh -NoProfile -File .\tools\capture-k02bs.ps1 -Seconds 90
    pwsh -NoProfile -File .\tools\capture-k02bs.ps1 -Seconds 90 -Device USBPcap2

  前提：已安装 USBPcap（内核驱动，装完需重启）与 Wireshark（提供 tshark）。
  抓包只旁路观测总线，不向设备写任何字节。
#>
param(
    [int]$Seconds = 90,
    [string]$Device = '',
    [string]$OutDir = ''
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($OutDir)) { $OutDir = Join-Path $repo 'captures' }
if (-not (Test-Path -LiteralPath $OutDir)) { New-Item -ItemType Directory -Path $OutDir -Force | Out-Null }

$tshark = @('C:\Program Files\Wireshark\tshark.exe', 'C:\Program Files (x86)\Wireshark\tshark.exe') |
    Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
if (-not $tshark) {
    $cmd = Get-Command tshark -ErrorAction SilentlyContinue
    if ($cmd) { $tshark = $cmd.Source }
}
if (-not $tshark) { throw 'tshark missing: install Wireshark first' }
"tshark=$tshark"

$ifaces = @()
foreach ($line in (& $tshark -D 2>&1)) {
    if ($line -match 'USBPcap(\d+)') { $ifaces += 'USBPcap' + $Matches[1] }
}
if ($ifaces.Count -eq 0) { throw 'no USBPcap interface: USBPcap not installed, or the machine has not been rebooted yet' }
'--- USBPcap interfaces ---'
$ifaces | ForEach-Object { "  $_" }

if ([string]::IsNullOrWhiteSpace($Device)) {
    '--- probing 3s per interface for 0x10D6 traffic ---'
    $best = ''
    $bestCount = 0
    foreach ($name in $ifaces) {
        $probe = Join-Path $OutDir ('probe-' + $name + '.pcapng')
        & $tshark -i $name -a duration:3 -w $probe -q 2>&1 | Out-Null
        $count = 0
        if (Test-Path -LiteralPath $probe) {
            $count = @(& $tshark -r $probe -Y 'usb.idVendor == 0x10d6' -T fields -e frame.number 2>&1).Count
            Remove-Item -LiteralPath $probe -Force -ErrorAction SilentlyContinue
        }
        "${name}: ${count} frame(s) of 0x10D6"
        if ($count -gt $bestCount) { $bestCount = $count; $best = $name }
    }
    if (-not $best) { throw 'no 0x10D6 traffic seen: plug the receiver into a rear mainboard USB port (skip the 05E3:0608 hub) and retry' }
    $Device = $best
    "selected interface: $Device ($bestCount frame(s))"
}

$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$pcap = Join-Path $OutDir ('k02bs-' + $stamp + '.pcapng')
"capturing $Seconds s -> $pcap"
& $tshark -i $Device -a duration:$Seconds -w $pcap -q
if ($LASTEXITCODE -ne 0) { throw "capture failed exit=$LASTEXITCODE" }
$kb = [math]::Round((Get-Item -LiteralPath $pcap).Length / 1KB, 1)
"captured: $pcap ($kb KB)"

'--- all 0x10D6 frames ---'
& $tshark -r $pcap -Y 'usb.idVendor == 0x10d6' -T fields -E separator=, -E quote=d -e frame.number -e frame.time_relative -e usb.src -e usb.dst -e usb.transfer_type -e usb.endpoint_address -e usb.capdata

'--- control transfers ---'
& $tshark -r $pcap -Y 'usb.idVendor == 0x10d6 && usb.transfer_type == 0x02' -T fields -E separator=, -E quote=d -e frame.number -e usb.setup.bRequest -e usb.setup.wValue -e usb.setup.wIndex -e usb.capdata

'--- interrupt transfers ---'
& $tshark -r $pcap -Y 'usb.idVendor == 0x10d6 && usb.transfer_type == 0x01' -T fields -E separator=, -E quote=d -e frame.number -e usb.endpoint_address -e usb.capdata

"file: $pcap"