<#
  One visible window for a real K02BS interaction capture.

  Why this exists: the earlier phased script started the trace from a HIDDEN
  elevated console, so nobody could tell when the 90 second window was open.
  Every "0 reports" result so far came from a window nobody was pressing keys
  in, which makes it useless as evidence. This script keeps the window visible,
  counts down loudly, then starts recording, so the timing is under the user's
  control instead of the script's.

  What it does, in one elevated session:
    1. logman create/update/start with (Default,FullDataBusTrace) so URB payload
       bytes actually reach the trace;
    2. a visible countdown so the user knows exactly when recording starts;
    3. battery-viewer.exe listen <Seconds>, which blocks while both vendor
       collections are watched;
    4. logman stop + tracerpt, then a summary counting 4801 / 10d6 / 0x41 / 0x55
       rows and printing the tail of the listen log;
    5. pauses at the end so the window stays readable.

  It only observes the bus: no report is ever written to the headset.

  Run it from an elevated terminal:
    pwsh -NoProfile -ExecutionPolicy Bypass -File tools\k02bs-capture-session.ps1
  Add -NoPause to skip the final Read-Host (for scripted use).
#>
param(
    [int]$Seconds = 45,
    [string]$OutDir = '',
    [string]$SessionName = 'K02BSLive',
    [int]$Countdown = 10,
    [string]$LiveName = 'usb-session',
    [switch]$NoPause
)

$ErrorActionPreference = 'Continue'
$repo = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($OutDir)) { $OutDir = Join-Path $repo 'captures' }
if (-not (Test-Path -LiteralPath $OutDir)) { New-Item -ItemType Directory -Path $OutDir -Force | Out-Null }
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$log = Join-Path $OutDir ('session-' + $stamp + '.log')

function Say([string]$text) {
    $line = '[{0}] {1}' -f (Get-Date -Format 'HH:mm:ss'), $text
    Write-Host $line
    Add-Content -LiteralPath $log -Value $line -Encoding UTF8
}

function Run-Logman {
    param([string[]]$logmanArgs)
    $global:LogmanExit = 0
    $out = @(& logman @logmanArgs 2>&1)
    $global:LogmanExit = [int]$LASTEXITCODE
    foreach ($line in $out) { Say ('    ' + [string]$line) }
    return [int]$global:LogmanExit
}

$elevated = $false
try {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    $elevated = $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
} catch { }

Write-Host ''
Write-Host '==================================================' -ForegroundColor Cyan
Write-Host '  K02BS USB 交互抓包（只旁路观测，不写设备）' -ForegroundColor Cyan
Write-Host '==================================================' -ForegroundColor Cyan
Say ('log=' + $log)
Say ('elevated=' + $elevated)
if (-not $elevated) {
    Write-Host ''
    Write-Host '需要管理员权限起跟踪会话：请用「终端(管理员)」重开本脚本。' -ForegroundColor Yellow
    Say 'not elevated; aborting'
    if (-not $NoPause) { Read-Host '按回车关闭' | Out-Null }
    exit 2
}

$etl = Join-Path $OutDir ($LiveName + '-' + $stamp + '.etl')
if (Test-Path -LiteralPath $etl) { Remove-Item -LiteralPath $etl -Force -ErrorAction SilentlyContinue }
Say '--- prepare trace session ---'
Say ('  etl target=' + $etl)
Say ('  stop exit=' + (Run-Logman @('stop', $SessionName, '-ets')))
Say ('  delete exit=' + (Run-Logman @('delete', $SessionName)))
Say ('  create exit=' + (Run-Logman @('create', 'trace', '-n', $SessionName, '-o', $etl, '-nb', '128', '640', '-bs', '128', '-f', 'bin', '-ct', 'perf')))

$providerSpecs = @(
    @{ Name = 'Microsoft-Windows-USB-USBXHCI'; Keywords = '(Default,FullDataBusTrace)' },
    @{ Name = 'Microsoft-Windows-USB-UCX'; Keywords = '(Default,FullDataBusTrace)' },
    @{ Name = 'Microsoft-Windows-USB-USBHUB3'; Keywords = '(Default,FullDataBusTrace)' },
    @{ Name = 'Microsoft-Windows-USB-USBPORT'; Keywords = '' },
    @{ Name = 'Microsoft-Windows-USB-USBHUB'; Keywords = '' }
)
foreach ($spec in $providerSpecs) {
    if ([string]::IsNullOrWhiteSpace($spec.Keywords)) {
        $code = Run-Logman @('update', 'trace', '-n', $SessionName, '-p', $spec.Name)
    } else {
        $code = Run-Logman @('update', 'trace', '-n', $SessionName, '-p', $spec.Name, $spec.Keywords)
        if ($code -ne 0) { $code = Run-Logman @('update', 'trace', '-n', $SessionName, '-p', $spec.Name) }
    }
    Say ('  update ' + $spec.Name + ' exit=' + $code)
}

$startCode = Run-Logman @('start', '-n', $SessionName)
Say ('start exit=' + $startCode)
if ($startCode -ne 0) {
    Write-Host '跟踪会话没起来，先看上面的 logman 输出。' -ForegroundColor Yellow
    if (-not $NoPause) { Read-Host '按回车关闭' | Out-Null }
    exit 3
}

Write-Host ''
Write-Host '准备好耳机，倒数结束就开始录音：' -ForegroundColor Green
Write-Host '  1) 转耳罩滚轮（音量加/减各几下）' -ForegroundColor Green
Write-Host '  2) 双击电源键 -> 切到蓝牙' -ForegroundColor Green
Write-Host '  3) 停 3 秒，再双击电源键 -> 切回 2.4G' -ForegroundColor Green
Write-Host '  4) 单击电源键一次' -ForegroundColor Green
Write-Host '  5) 长按电源键约 2 秒（关机了就再开一次）' -ForegroundColor Green
Write-Host '  6) 麦克风静音键（若有）按一次' -ForegroundColor Green
Write-Host '  7) 最后再转几下滚轮' -ForegroundColor Green
Write-Host ''
for ($i = $Countdown; $i -ge 1; $i--) {
    Write-Host ("    {0,2}" -f $i) -ForegroundColor Yellow
    Start-Sleep -Seconds 1
}
Write-Host ''
Write-Host '*** 开始录音，现在按上面那套动作操作 ***' -ForegroundColor Cyan
Say 'countdown finished; recording starts now'

$exe = Join-Path $repo 'target\debug\battery-viewer.exe'
if (Test-Path -LiteralPath $exe) {
    Say ('listen ' + $Seconds + ' per vendor collection (about ' + (2 * ($Seconds + 2)) + ' s)')
    try { Start-Process -FilePath $exe -ArgumentList 'listen', "$Seconds" -Wait | Out-Null }
    catch { Say ('listen failed: ' + $_.Exception.Message) }
} else {
    Say 'battery-viewer.exe missing: waiting out the window with no HID listener'
    Start-Sleep -Seconds (2 * ($Seconds + 2))
}

Say '--- stop trace ---'
Say ('  stop exit=' + (Run-Logman @('stop', $SessionName)))
Start-Sleep -Milliseconds 1200
Say ('  delete exit=' + (Run-Logman @('delete', $SessionName)))

# Prefer this run's ETL. Falling back to "newest matching file" once picked up a
# leftover from an earlier attempt and analysed the wrong capture.
$etls = @()
if (Test-Path -LiteralPath $etl) { $etls += Get-Item -LiteralPath $etl }
$etls += @(Get-ChildItem -LiteralPath $OutDir -Filter ($LiveName + '*.etl') -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending)
if ($etls.Count -eq 0) {
    Say 'no ETL produced'
} else {
    $etlPath = $etls[0].FullName
    Say ('etl=' + $etlPath + ' size=' + $etls[0].Length)
    $csv = Join-Path $OutDir ($LiveName + '-' + $stamp + '.csv')
    $traceOut = @(& tracerpt $etlPath -o $csv -of CSV -y 2>&1)
    foreach ($line in ($traceOut | Select-Object -Last 3)) { Say ('    tracerpt: ' + [string]$line) }
    if (Test-Path -LiteralPath $csv) {
        $csvSize = [math]::Round((Get-Item -LiteralPath $csv).Length / 1KB, 1)
        Say ('csv=' + $csv + ' (' + $csvSize + ' KB)')
        foreach ($needle in @('4801', '10d6', '0x41', '0x55')) {
            $n = @(Select-String -LiteralPath $csv -SimpleMatch $needle).Count
            Say ('rows with ' + $needle + ' = ' + $n)
            Write-Host ('   ' + $needle + ' : ' + $n) -ForegroundColor Cyan
        }
    }
}

$listenLog = Get-ChildItem -LiteralPath (Join-Path $repo 'target\debug\logs') -Filter 'listen-*.log' -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if ($listenLog) {
    Say ('--- ' + $listenLog.Name + ' ---')
    Get-Content -LiteralPath $listenLog.FullName | ForEach-Object { Say ('  ' + $_) }
}

$nodes = @(Get-PnpDevice -PresentOnly -ErrorAction SilentlyContinue | Where-Object { $_.InstanceId -like '*VID_10D6*' })
Say ('headset nodes=' + $nodes.Count + ' not-ok=' + @($nodes | Where-Object { $_.Status -ne 'OK' }).Count)
Say 'done'

Write-Host ''
Write-Host ('日志：' + $log) -ForegroundColor Green
if (-not $NoPause) { Read-Host '按回车关闭' | Out-Null }
exit 0
