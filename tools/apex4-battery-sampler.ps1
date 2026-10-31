# 只读采样器：从飞智空间站 4 官方后台日志里取最近的心跳应答，
# 打印电量字节（索引 23/24/25/26）并追加到对照 CSV。
# 不打开驱动通道、不停止服务、不修改官方安装文件。
param(
    [string]$Label = 'sample',
    [string]$CsvPath = 'docs/apex4-charge-discharge.csv',
    [int]$Tail = 600
)

$logDir = 'E:\software\FlydigiSpaceStation4\Logs'
$newest = Get-ChildItem -LiteralPath $logDir -Filter 'service_log_*.txt' -ErrorAction SilentlyContinue |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First 1
if ($null -eq $newest) {
    Write-Output 'NO_SERVICE_LOG'
    exit 1
}

$pattern = 'cmdId: 0x10 ack:([0-9A-Fa-f-]+)'
$samples = New-Object System.Collections.Generic.List[string[]]
foreach ($hit in Select-String -LiteralPath $newest.FullName -Pattern $pattern) {
    $bytes = $hit.Matches[0].Groups[1].Value.Split('-')
    if ($bytes.Count -lt 32) { continue }
    $samples.Add($bytes)
}
if ($samples.Count -eq 0) {
    Write-Output 'NO_HEARTBEAT_SAMPLE'
    exit 1
}

# 只看最近 Tail 条，用来统计这一窗口里是否出现过非零电量。
$start = [Math]::Max(0, $samples.Count - $Tail)
$window = $samples.GetRange($start, $samples.Count - $start)

$last = $samples[$samples.Count - 1]
$batteryRaw = [Convert]::ToInt32($last[23], 16)
$level = $batteryRaw -band 0x0F
$state = $batteryRaw -shr 4
$firmwareHigh = [Convert]::ToInt32($last[22], 16)
$firmwareLow = [Convert]::ToInt32($last[21], 16)
$firmware = '{0}.{1}.{2}.{3}' -f ($firmwareHigh -shr 4), ($firmwareHigh -band 0x0F), ($firmwareLow -shr 4), ($firmwareLow -band 0x0F)
$connection = 'USB'
if ($last[25] -eq '00') { $connection = '2.4G' }

$nonZero = 0
foreach ($sample in $window) {
    if ($sample[23] -ne '00') { $nonZero++ }
}

Write-Output ('label={0} source={1} window={2} nonZero={3}' -f $Label, $newest.Name, $window.Count, $nonZero)
Write-Output ('batteryRaw={0} level={1} state={2} byte24={3} byte25={4}({5}) byte26={6} firmware={7}' -f $last[23], $level, $state, $last[24], $last[25], $connection, $last[26], $firmware)

$row = [pscustomobject]@{
    SampledAt     = (Get-Date -Format 'yyyy-MM-dd HH:mm:ss')
    Label         = $Label
    Model         = $last[16]
    BatteryRaw    = $last[23]
    Level         = $level
    State         = $state
    Byte24        = $last[24]
    Byte25        = $last[25]
    Byte26        = $last[26]
    Connection    = $connection
    Firmware      = $firmware
    WindowSize    = $window.Count
    WindowNonZero = $nonZero
    SourceLog     = $newest.Name
}

$dir = Split-Path -Parent $CsvPath
if ($dir -and -not (Test-Path -LiteralPath $dir)) {
    New-Item -ItemType Directory -Path $dir | Out-Null
}
$row | Export-Csv -LiteralPath $CsvPath -Append -NoTypeInformation -Encoding utf8
Write-Output ('appended -> {0}' -f $CsvPath)
