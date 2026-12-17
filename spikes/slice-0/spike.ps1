# Spike da slice 0: testa, com usuário padrão (sem elevação), as três APIs de risco do TRD.
# Uso: powershell -NoProfile -ExecutionPolicy Bypass -File spike.ps1
$src = @'
using System;
using System.Runtime.InteropServices;
using System.Threading;
using Microsoft.Win32.SafeHandles;

public static class Spike {
    [DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode)]
    static extern SafeFileHandle CreateFileW(string name, uint access, uint share, IntPtr sa, uint disp, uint flags, IntPtr tmpl);
    [DllImport("kernel32.dll", SetLastError=true)]
    static extern bool DeviceIoControl(SafeFileHandle h, uint code, IntPtr inBuf, uint inSize, byte[] outBuf, uint outSize, out uint returned, IntPtr ov);
    [DllImport("powrprof.dll")]
    static extern uint CallNtPowerInformation(int level, IntPtr inBuf, uint inSize, byte[] outBuf, uint outSize);
    [DllImport("ntdll.dll")]
    static extern uint NtQuerySystemInformation(int cls, byte[] buf, uint len, out uint retLen);
    [DllImport("kernel32.dll", SetLastError=true)]
    static extern bool GetSystemTimes(out long idle, out long kernel, out long user);

    const uint IOCTL_DISK_PERFORMANCE = 0x00070020;

    static bool DiskPerf(string path, out long read, out long written, out int err) {
        read = 0; written = 0; err = 0;
        using (SafeFileHandle h = CreateFileW(path, 0, 3, IntPtr.Zero, 3, 0, IntPtr.Zero)) {
            if (h.IsInvalid) { err = Marshal.GetLastWin32Error(); return false; }
            byte[] buf = new byte[256]; uint ret;
            if (!DeviceIoControl(h, IOCTL_DISK_PERFORMANCE, IntPtr.Zero, 0, buf, (uint)buf.Length, out ret, IntPtr.Zero)) {
                err = Marshal.GetLastWin32Error(); return false;
            }
            read = BitConverter.ToInt64(buf, 0); written = BitConverter.ToInt64(buf, 8);
            return true;
        }
    }

    public static void Disk(string[] paths) {
        Console.WriteLine("== 1. IOCTL_DISK_PERFORMANCE (acesso 0) ==");
        foreach (string p in paths) {
            long r1, w1, r2, w2; int e;
            if (!DiskPerf(p, out r1, out w1, out e)) { Console.WriteLine("{0}: FALHA win32={1}", p, e); continue; }
            Thread.Sleep(2000);
            DiskPerf(p, out r2, out w2, out e);
            Console.WriteLine("{0}: OK BytesRead={1} BytesWritten={2} | delta 2s: read={3} B write={4} B", p, r1, w1, r2 - r1, w2 - w1);
        }
    }

    public static void Freq(int cpus, int samples) {
        Console.WriteLine("== 2. CallNtPowerInformation(ProcessorInformation) ==");
        for (int s = 0; s < samples; s++) {
            byte[] buf = new byte[cpus * 24];
            uint st = CallNtPowerInformation(11, IntPtr.Zero, 0, buf, (uint)buf.Length);
            if (st != 0) { Console.WriteLine("FALHA ntstatus=0x{0:X8}", st); return; }
            int min = int.MaxValue, max = 0, maxMhz = 0, limit = 0;
            for (int i = 0; i < cpus; i++) {
                int cur = BitConverter.ToInt32(buf, i * 24 + 8);
                maxMhz = BitConverter.ToInt32(buf, i * 24 + 4);
                limit = BitConverter.ToInt32(buf, i * 24 + 12);
                if (cur < min) min = cur; if (cur > max) max = cur;
            }
            Console.WriteLine("amostra {0}: CurrentMhz min={1} max={2} | MaxMhz={3} MhzLimit={4}", s, min, max, maxMhz, limit);
            Thread.Sleep(1000);
        }
    }

    static long[][] Cores(int cpus, out uint st) {
        byte[] buf = new byte[cpus * 48]; uint ret;
        st = NtQuerySystemInformation(8, buf, (uint)buf.Length, out ret);
        long[][] r = new long[cpus][];
        for (int i = 0; i < cpus; i++) {
            r[i] = new long[] { BitConverter.ToInt64(buf, i * 48), BitConverter.ToInt64(buf, i * 48 + 8), BitConverter.ToInt64(buf, i * 48 + 16) };
        }
        return r;
    }

    public static void PerCore(int cpus) {
        Console.WriteLine("== 3. NtQuerySystemInformation(SystemProcessorPerformanceInformation) ==");
        uint st; long gi1, gk1, gu1, gi2, gk2, gu2;
        long[][] a = Cores(cpus, out st);
        if (st != 0) { Console.WriteLine("FALHA ntstatus=0x{0:X8}", st); return; }
        GetSystemTimes(out gi1, out gk1, out gu1);
        Thread.Sleep(1000);
        long[][] b = Cores(cpus, out st);
        GetSystemTimes(out gi2, out gk2, out gu2);
        long sk = 0, si = 0, su = 0; double minWall = 1e9, maxWall = 0;
        string line = "";
        for (int i = 0; i < cpus; i++) {
            long di = b[i][0] - a[i][0], dk = b[i][1] - a[i][1], du = b[i][2] - a[i][2];
            si += di; sk += dk; su += du;
            double wall = (dk + du) / 1e7;
            if (wall < minWall) minWall = wall; if (wall > maxWall) maxWall = wall;
            double busy = (dk + du) > 0 ? 100.0 * (1.0 - (double)di / (dk + du)) : 0;
            line += busy.ToString("F0") + " ";
        }
        Console.WriteLine("OK. uso % por nucleo (1 - dIdle/(dKernel+dUser)): {0}", line);
        Console.WriteLine("(dKernel+dUser) por nucleo em 1 s: min={0:F3} s max={1:F3} s  (~1.0 => KernelTime inclui idle)", minWall, maxWall);
        Console.WriteLine("soma nucleos: idle={0} kernel={1} user={2}", si, sk, su);
        Console.WriteLine("GetSystemTimes: idle={0} kernel={1} user={2}", gi2 - gi1, gk2 - gk1, gu2 - gu1);
        Console.WriteLine("total % via nucleos={0:F1}  via GetSystemTimes={1:F1}",
            100.0 * (1.0 - (double)si / (sk + su)),
            100.0 * (1.0 - (double)(gi2 - gi1) / ((gk2 - gk1) + (gu2 - gu1))));
    }
}
'@
Add-Type -TypeDefinition $src

$p = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
"elevado=" + $p.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
$cpus = [Environment]::ProcessorCount
"processadores logicos=$cpus"

$vols = [IO.DriveInfo]::GetDrives() | Where-Object { $_.DriveType -eq 'Fixed' } | ForEach-Object { '\\.\' + $_.Name.TrimEnd('\') }
[Spike]::Disk([string[]]($vols + '\\.\PhysicalDrive0'))
[Spike]::Freq($cpus, 3)

# carga de 1 nucleo por ~3 s para ver se CurrentMhz reage
$job = Start-Job { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.ElapsedMilliseconds -lt 4000) { } }
Start-Sleep -Milliseconds 500
"-- sob carga de 1 nucleo --"
[Spike]::Freq($cpus, 3)
[Spike]::PerCore($cpus)
Remove-Job $job -Force
