$ErrorActionPreference = 'Continue'
$log = 'E:\Projects\2.4G-battery-viewer\tools\usbpcap-init.log'
function W([string]$t) { Add-Content -LiteralPath $log -Value $t -Encoding UTF8 }
Set-Content -LiteralPath $log -Value ('=== init ' + (Get-Date -Format o) + ' ===') -Encoding UTF8
W ('svc before: ' + (((sc.exe query USBPcap) | Out-String) -replace '\s+', ' ').Trim())
W '--- stop ---'
W (((sc.exe stop USBPcap) | Out-String).Trim())
Start-Sleep -Milliseconds 1200
W '--- USBPcapCMD -I ---'
W (((& 'C:\Program Files\USBPcap\USBPcapCMD.exe' -I 2>&1) | Out-String).Trim())
W ('exit=' + $LASTEXITCODE)
W '--- services key ---'
W (((reg.exe query 'HKLM\SYSTEM\CurrentControlSet\Services\USBPcap' /s 2>&1) | Out-String).Trim())
W '--- control search ---'
W (((reg.exe query 'HKLM\SYSTEM\CurrentControlSet\Control' /s /f USBPcap 2>&1) | Out-String).Trim())
W '--- start ---'
W (((sc.exe start USBPcap) | Out-String).Trim())
Start-Sleep -Milliseconds 1500
W ('svc after: ' + (((sc.exe query USBPcap) | Out-String) -replace '\s+', ' ').Trim())
