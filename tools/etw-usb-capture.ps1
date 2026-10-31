<#
  Windows USB ETW capture for the XIBERIA K02BS (10d6:4801).

  Why this is phased: an elevated console that owns the whole capture window can
  be closed mid-run. That happened once - the process exited with 0xC000013A
  (STATUS_CONTROL_C_EXIT) right after the capture started, and the trace was
  lost. Now '-Phase start' only creates, configures and starts the session (a
  few seconds), then spawns a hidden elevated child with '-Phase stop
  -DelaySeconds N' that stops the session, converts the ETL and writes the
  analysis on its own. Closing the console can no longer lose the capture.

  Logman rejects several -p arguments in one call (observed: 「参数 p 定义的次数
  过多」 then 「参数错误」), so the documented create -> update -p (one per
  provider) -> start -n sequence is used. The keyword list decides whether URB
  payload bytes reach the trace at all, hence FullDataBusTrace.

  Must run elevated for start/stop:
    Start-Process pwsh -Verb RunAs -ArgumentList '-NoProfile','-File','tools\etw-usb-capture.ps1','-Phase','start','-Seconds','120'
#>
param(
    [int]$Seconds = 90,
    [string]$OutDir = '',
    [string]$SessionName = 'K02BSUsbEtw',
    [bool]$WarmScan = $true,
    [string]$RestartInstance = '',
    [switch]$QueryWrites,
    [ValidateSet('both', 'start', 'stop')]
    [string]$Phase = 'both',
    [int]$DelaySeconds = 0,
    [string]$LiveName = 'usb-lived'
)

$ErrorActionPreference = 'Continue'
$repo = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($OutDir)) { $OutDir = Join-Path $repo 'captures' }
if (-not (Test-Path -LiteralPath $OutDir)) { New-Item -ItemType Directory -Path $OutDir -Force | Out-Null }
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$log = Join-Path $OutDir ('etw-' + $Phase + '-' + $stamp + '.log')

function Say([string]$text) {
    $line = '[{0}] {1}' -f (Get-Date -Format 'HH:mm:ss'), $text
    # Write-Host keeps the message out of the pipeline: Run-Logman's return value
    # is the logman exit code, and echoing to the pipeline turned it into an
    # array whose truthiness read as failure.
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

$providerSpecs = @(
    [pscustomobject]@{ Name = 'Microsoft-Windows-USB-USBXHCI'; Keywords = '(Default,FullDataBusTrace)' },
    [pscustomobject]@{ Name = 'Microsoft-Windows-USB-UCX'; Keywords = '(Default,FullDataBusTrace)' },
    [pscustomobject]@{ Name = 'Microsoft-Windows-USB-USBHUB3'; Keywords = '(Default,FullDataBusTrace)' },
    [pscustomobject]@{ Name = 'Microsoft-Windows-USB-USBPORT'; Keywords = '' },
    [pscustomobject]@{ Name = 'Microsoft-Windows-USB-USBHUB'; Keywords = '' }
)

function Start-Trace {
    $etl = Join-Path $OutDir ($LiveName + '.etl')
    Say '--- stop/delete any previous session ---'
    Say ('  stop exit=' + (Run-Logman @('stop', $SessionName, '-ets')))
    Say ('  delete exit=' + (Run-Logman @('delete', $SessionName)))
    Say '--- create trace session ---'
    $code = Run-Logman @('create', 'trace', '-n', $SessionName, '-o', $etl, '-nb', '128', '640', '-bs', '128', '-f', 'bin', '-ct', 'perf')
    Say ('create exit=' + $code)
    if ($code -ne 0) { return $false }
    foreach ($spec in $providerSpecs) {
        Say ('--- update trace: ' + $spec.Name + ' ' + $spec.Keywords + ' ---')
        if ([string]::IsNullOrWhiteSpace($spec.Keywords)) {
            $code = Run-Logman @('update', 'trace', '-n', $SessionName, '-p', $spec.Name)
        } else {
            $code = Run-Logman @('update', 'trace', '-n', $SessionName, '-p', $spec.Name, $spec.Keywords)
            if ($code -ne 0) {
                Say '    keyword form rejected; retrying without keywords (payload bytes may be missing)'
                $code = Run-Logman @('update', 'trace', '-n', $SessionName, '-p', $spec.Name)
            }
        }
        Say ('    update exit=' + $code)
    }
    Say '--- start ---'
    $code = Run-Logman @('start', '-n', $SessionName)
    Say ('start exit=' + $code)
    return ($code -eq 0)
}

function Convert-Trace {
    $etls = @(Get-ChildItem -LiteralPath $OutDir -Filter ($LiveName + '*.etl') -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending)
    if ($etls.Count -eq 0) {
        Say 'no ETL produced'
        return
    }
    $etlPath = $etls[0].FullName
    Say ('etl=' + $etlPath + ' size=' + $etls[0].Length)
    $csv = Join-Path $OutDir ($LiveName + '-' + $stamp + '.csv')
    Say '--- tracerpt ---'
    $traceOut = @(& tracerpt $etlPath -o $csv -of CSV -y 2>&1)
    foreach ($line in ($traceOut | Select-Object -Last 6)) { Say ('    tracerpt: ' + [string]$line) }
    if (-not (Test-Path -LiteralPath $csv)) {
        Say 'tracerpt produced no CSV; the ETL is kept for later analysis'
        return
    }
    Say ('csv=' + $csv + ' size=' + (Get-Item -LiteralPath $csv).Length)
    $counts = @{}
    $scanned = 0
    foreach ($row in (Get-Content -LiteralPath $csv -TotalCount 80000 | Select-Object -Skip 1)) {
        $scanned++
        $name = ($row -split ',', 2)[0].Trim('"')
        if ($name) { $counts[$name] = 1 + $counts[$name] }
    }
    Say ('rows scanned=' + $scanned)
    $counts.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 10 | ForEach-Object { Say ('  event ' + $_.Key + ' x' + $_.Value) }
    Say ('rows mentioning 10d6 = ' + @(Select-String -LiteralPath $csv -SimpleMatch '10d6').Count)
    Say ('rows mentioning 4801 = ' + @(Select-String -LiteralPath $csv -SimpleMatch '4801').Count)
    Say ('rows mentioning 0x41 = ' + @(Select-String -LiteralPath $csv -SimpleMatch '0x41').Count)
    $nodes = @(Get-PnpDevice -PresentOnly -ErrorAction SilentlyContinue | Where-Object { $_.InstanceId -like '*VID_10D6*' })
    Say ('headset nodes=' + $nodes.Count + ' not-ok=' + @($nodes | Where-Object { $_.Status -ne 'OK' }).Count)
}

function Stop-Trace {
    if ($DelaySeconds -gt 0) {
        Say ('waiting ' + $DelaySeconds + ' s before stopping (the capture window)')
        Start-Sleep -Seconds $DelaySeconds
    }
    Say '--- stop ---'
    Say ('  stop exit=' + (Run-Logman @('stop', $SessionName)))
    Start-Sleep -Milliseconds 1200
    Say ('  delete exit=' + (Run-Logman @('delete', $SessionName)))
    Convert-Trace
}

Say ('phase=' + $Phase + ' log=' + $log)
$elevated = $false
try {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    $elevated = $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
} catch { }
Say ('elevated=' + $elevated)

if ($Phase -eq 'start') {
    if (-not (Start-Trace)) {
        Say 'trace session did not start'
        exit 3
    }
    $childArgs = @(
        '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $PSCommandPath,
        '-Phase', 'stop', '-DelaySeconds', "$Seconds",
        '-SessionName', $SessionName, '-OutDir', $OutDir, '-LiveName', $LiveName
    )
    try {
        $child = Start-Process -FilePath (Get-Process -Id $PID).Path -ArgumentList $childArgs -WindowStyle Hidden -PassThru -ErrorAction Stop
        Say ('detached stop child pid=' + $child.Id + ' delay=' + $Seconds + 's')
    } catch {
        Say ('detached stop child failed: ' + $_.Exception.Message)
    }
    Say ('trace started; capture window ' + $Seconds + ' s; this console can be closed')
    exit 0
}

if ($Phase -eq 'stop') {
    Stop-Trace
    exit 0
}

if (-not (Start-Trace)) { exit 3 }

if ($WarmScan) {
    $exe = Join-Path $repo 'target\debug\battery-viewer.exe'
    if (Test-Path -LiteralPath $exe) {
        Say 'warm scan: battery-viewer.exe k02bs-scan (read-only, no vendor writes)'
        try { Start-Process -FilePath $exe -ArgumentList 'k02bs-scan' -Wait | Out-Null } catch { Say ('  warm scan failed: ' + $_.Exception.Message) }
    } else {
        Say 'warm scan skipped: target\debug\battery-viewer.exe missing'
    }
}

if ($QueryWrites) {
    $exe = Join-Path $repo 'target\debug\battery-viewer.exe'
    if (Test-Path -LiteralPath $exe) {
        Say 'query writes: battery-viewer.exe k02bs-query with K02BS_SCAN_WRITE=1'
        $env:K02BS_SCAN_WRITE = '1'
        try { Start-Process -FilePath $exe -ArgumentList 'k02bs-query' -Wait | Out-Null } catch { Say ('  query failed: ' + $_.Exception.Message) }
        Remove-Item Env:\K02BS_SCAN_WRITE -ErrorAction SilentlyContinue
    } else {
        Say 'query writes skipped: target\debug\battery-viewer.exe missing'
    }
}

if (-not [string]::IsNullOrWhiteSpace($RestartInstance)) {
    Say ('--- restart device: ' + $RestartInstance + ' ---')
    $pnputilOut = @(& pnputil /restart-device $RestartInstance 2>&1)
    foreach ($line in $pnputilOut) { Say ('    pnputil: ' + [string]$line) }
    Start-Sleep -Seconds 5
}

Say ('capturing for about ' + $Seconds + ' s')
Start-Sleep -Seconds $Seconds
Stop-Trace
exit 0
