<#
  Read Apex 4 device-info replies through the already installed Flydigi filter.
  The legacy 3.x service owns the filter's single receive port, so pause that
  service for this bounded probe and restore it in finally. No driver install,
  mode switch, mapping change or firmware command is performed.
#>
param([int]$Samples = 3)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$captureDir = Join-Path $repo 'captures'
New-Item -ItemType Directory -Path $captureDir -Force | Out-Null
$logPath = Join-Path $captureDir ("apex4-live-{0}.log" -f (Get-Date -Format 'yyyyMMdd-HHmmss'))
function Write-ProbeLog([string]$Message) {
    $line = '[{0}] {1}' -f (Get-Date -Format o), $Message
    Add-Content -LiteralPath $logPath -Value $line -Encoding UTF8
    Write-Output $line
}

$principal = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Write-ProbeLog 'Administrator access is required to open the existing Flydigi filter port.'
    exit 1
}
if ($Samples -lt 1 -or $Samples -gt 10) { throw 'Samples must be between 1 and 10.' }

# 4.x owns the same exclusive driver port; its supported status pipe should
# be used instead of interrupting the new backend and its mapping tasks.
$spaceStation4 = Get-Service -Name 'Flydigi Space Station Service' -ErrorAction SilentlyContinue
if ($spaceStation4 -and $spaceStation4.Status -ne 'Stopped') {
    throw 'Space Station 4.x is active. Use battery-viewer.exe apex4-probe through its status pipe.'
}

Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;

public sealed class Apex4StatusChannel : IDisposable {
    [StructLayout(LayoutKind.Sequential)] private struct Overlapped {
        public UIntPtr Internal, InternalHigh;
        public uint Offset, OffsetHigh;
        public IntPtr Event;
    }
    [DllImport("kernel32", CharSet=CharSet.Unicode, SetLastError=true)]
    private static extern IntPtr CreateFileW(string path, uint access, uint share, IntPtr sa, uint mode, uint flags, IntPtr template);
    [DllImport("kernel32", SetLastError=true)] private static extern bool CloseHandle(IntPtr handle);
    [DllImport("kernel32", SetLastError=true)] private static extern IntPtr CreateEventW(IntPtr sa, bool manual, bool initial, IntPtr name);
    [DllImport("kernel32", SetLastError=true)] private static extern uint WaitForSingleObject(IntPtr handle, uint milliseconds);
    [DllImport("kernel32", SetLastError=true)] private static extern bool GetOverlappedResult(IntPtr handle, IntPtr ov, out uint transferred, bool wait);
    [DllImport("kernel32", SetLastError=true)] private static extern bool CancelIoEx(IntPtr handle, IntPtr ov);
    [DllImport("kernel32", SetLastError=true)] private static extern bool ResetEvent(IntPtr handle);
    [DllImport("kernel32", SetLastError=true)] private static extern bool DeviceIoControl(IntPtr handle, uint code, byte[] input, uint inLength, IntPtr output, uint outLength, out uint returned, IntPtr ov);
    [DllImport("fltlib", CharSet=CharSet.Unicode)] private static extern int FilterConnectCommunicationPort(string name, uint options, IntPtr context, ushort contextSize, IntPtr sa, out IntPtr port);
    [DllImport("fltlib")] private static extern int FilterGetMessage(IntPtr port, IntPtr buffer, uint length, IntPtr ov);

    private IntPtr control, port, signal, buffer, ov;
    private bool pending;
    public Apex4StatusChannel() {
        try {
            control = CreateFileW(@"\\.\XboxFilter", 0xC0000000u, 0, IntPtr.Zero, 3, 0x80, IntPtr.Zero);
            if (control == new IntPtr(-1)) { control = IntPtr.Zero; throw new Win32Exception(); }
            int status = FilterConnectCommunicationPort(@"\XboxFilterPort", 0, IntPtr.Zero, 0, IntPtr.Zero, out port);
            if (status < 0) { port = IntPtr.Zero; Marshal.ThrowExceptionForHR(status); }
            signal = CreateEventW(IntPtr.Zero, true, false, IntPtr.Zero);
            if (signal == IntPtr.Zero) throw new Win32Exception();
            buffer = Marshal.AllocHGlobal(64);
            ov = Marshal.AllocHGlobal(Marshal.SizeOf(typeof(Overlapped)));
        } catch { Dispose(); throw; }
    }
    public byte[] Query(uint milliseconds) {
        var deadline = DateTime.UtcNow.AddMilliseconds(milliseconds);
        var request = new byte[15];
        request[0] = 0xA5; request[1] = 0x10; request[14] = 0xB5;
        bool sent = false;
        while (DateTime.UtcNow < deadline) {
            ResetEvent(signal);
            Marshal.StructureToPtr(new Overlapped { Event = signal }, ov, false);
            Marshal.Copy(new byte[64], 0, buffer, 64);
            int status = FilterGetMessage(port, buffer, 64, ov);
            pending = status == unchecked((int)0x800703E5);
            if (status < 0 && !pending) Marshal.ThrowExceptionForHR(status);
            try {
                if (!sent) {
                    uint written;
                    if (!DeviceIoControl(control, 0xC07FE004u, request, (uint)request.Length, IntPtr.Zero, 0, out written, IntPtr.Zero)) throw new Win32Exception();
                    sent = true;
                }
                if (pending) {
                    uint remaining = (uint)Math.Max(1, (deadline - DateTime.UtcNow).TotalMilliseconds);
                    if (WaitForSingleObject(signal, remaining) != 0) return null;
                    uint transferred;
                    if (!GetOverlappedResult(port, ov, out transferred, false)) throw new Win32Exception();
                    pending = false;
                }
                // The DLL's callback starts after 24 bytes (message header plus
                // filter metadata), then skips the 8-byte USB pipe handle.
                var report = new byte[32];
                Marshal.Copy(IntPtr.Add(buffer, 32), report, 0, report.Length);
                if (report[14] == 0xA5 && report[15] == 0x10) return report;
            } finally { CancelRead(); }
        }
        return null;
    }
    private void CancelRead() {
        if (!pending) return;
        CancelIoEx(port, ov);
        uint dropped;
        // The unmanaged buffers must outlive the cancelled asynchronous read.
        GetOverlappedResult(port, ov, out dropped, true);
        pending = false;
    }
    public void Dispose() {
        CancelRead();
        if (port != IntPtr.Zero) { CloseHandle(port); port = IntPtr.Zero; }
        if (control != IntPtr.Zero) { CloseHandle(control); control = IntPtr.Zero; }
        if (signal != IntPtr.Zero) { CloseHandle(signal); signal = IntPtr.Zero; }
        if (ov != IntPtr.Zero) { Marshal.FreeHGlobal(ov); ov = IntPtr.Zero; }
        if (buffer != IntPtr.Zero) { Marshal.FreeHGlobal(buffer); buffer = IntPtr.Zero; }
    }
}
'@

$service = Get-Service -Name FDGMonitorService
$restoreService = $service.Status -eq 'Running'
$channel = $null
try {
    if ($restoreService) {
        Write-ProbeLog 'Temporarily stopping FDGMonitorService to release its single filter port.'
        Stop-Service -Name FDGMonitorService
        $service.WaitForStatus('Stopped', [TimeSpan]::FromSeconds(15))
    }
    $driver = Get-Service -Name 'Xbox360Filter64.sys'
    if ($driver.Status -ne 'Running') {
        Write-ProbeLog 'Starting the already installed Xbox360Filter64.sys driver.'
        Start-Service -Name 'Xbox360Filter64.sys'
        $driver.WaitForStatus('Running', [TimeSpan]::FromSeconds(10))
    }
    $channel = [Apex4StatusChannel]::new()
    for ($sample = 1; $sample -le $Samples; $sample++) {
        Write-ProbeLog "sample=$sample query=A5 10 (device info only)"
        $report = $channel.Query(1500)
        if ($null -eq $report) {
            Write-ProbeLog 'No matching device-info reply within 1500 ms.'
        } else {
            $hex = [BitConverter]::ToString($report).Replace('-', ' ')
            Write-ProbeLog ("model={0} batteryRaw=0x{1:X2} connection={2} report={3}" -f $report[16], $report[23], $report[25], $hex)
        }
        if ($sample -lt $Samples) { Start-Sleep -Milliseconds 600 }
    }
} catch {
    Write-ProbeLog ("ERROR: " + $_.Exception.ToString())
    throw
} finally {
    if ($null -ne $channel) { $channel.Dispose() }
    if ($restoreService) {
        Write-ProbeLog 'Restoring FDGMonitorService.'
        Start-Service -Name FDGMonitorService
        $service.WaitForStatus('Running', [TimeSpan]::FromSeconds(15))
        Write-ProbeLog 'FDGMonitorService restored.'
    }
}
