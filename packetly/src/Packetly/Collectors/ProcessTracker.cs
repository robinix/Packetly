using System.Collections.Concurrent;
using System.Runtime.InteropServices;
using System.Text;
using Packetly.Interop;

namespace Packetly.Collectors;

/// <summary>
/// Keeps a thread-safe live PID → image path map. Full paths come from
/// QueryFullProcessImageNameW; when a process cannot be opened (protected
/// processes, system services) the snapshot's exe name is recorded immediately
/// as a "name:" fallback while still retrying full-path resolution up to
/// MaxResolveAttempts times.
/// </summary>
internal sealed class ProcessTracker
{
    private const int MaxResolveAttempts = 3;
    private const long ExitRetentionSeconds = 5;
    private readonly ConcurrentDictionary<int, string> _paths = new();
    private readonly ConcurrentDictionary<int, int> _attempts = new();
    private readonly ConcurrentDictionary<int, long> _exited = new();
    private volatile Dictionary<int, string> _lastAlive = new();
    private static readonly object _driveLock = new();
    private static Dictionary<string, string>? _deviceMap;

    public string GetPath(int pid)
    {
        if (pid == 0 || pid == 4) return "name:System";
        return _paths.TryGetValue(pid, out var p) ? p : "";
    }

    public int Count => _paths.Count;

    public string? LastDiagnostic { get; private set; }
    public int LastOpenError { get; private set; }
    public int LastQueryError { get; private set; }

    public bool WasInLastSnapshot(int pid) => _lastAlive.ContainsKey(pid);

    /// <summary>
    /// Fast on-demand resolution for PIDs that spawned after the last 2s
    /// snapshot refresh — catches short-lived processes before they exit.
    /// </summary>
    public string TryResolveLive(int pid)
    {
        if (pid == 0 || pid == 4) return "name:System";
        if (_paths.TryGetValue(pid, out var existing) && !existing.StartsWith("name:", StringComparison.Ordinal))
            return existing;

        var full = QueryProcessPath(pid);
        if (full != null)
        {
            _exited.TryRemove(pid, out _);
            _paths[pid] = full;
            _attempts[pid] = MaxResolveAttempts;
            return full;
        }
        return existing ?? "";
    }

    public void OnProcessStart(int pid, string? imagePath)
    {
        if (pid <= 0 || pid == 4) return;
        _exited.TryRemove(pid, out _);
        if (!string.IsNullOrWhiteSpace(imagePath))
        {
            var normalized = DevicePathToWin32(imagePath);
            if (Path.IsPathRooted(normalized) || normalized.Contains('\\'))
            {
                _paths[pid] = normalized;
                _attempts[pid] = MaxResolveAttempts;
                return;
            }
            if (!_paths.TryGetValue(pid, out var existing) || existing.StartsWith("name:", StringComparison.Ordinal))
            {
                _paths[pid] = "name:" + normalized;
                _attempts[pid] = 0;
            }
        }
        TryResolveLive(pid);
    }

    public void OnProcessStop(int pid, long nowUtc)
    {
        if (pid <= 0 || pid == 4) return;
        if (_paths.ContainsKey(pid))
            _exited[pid] = nowUtc + ExitRetentionSeconds;
    }

    internal static string DevicePathToWin32(string path)
    {
        var clean = path.Trim();
        if (clean.StartsWith(@"\??\", StringComparison.Ordinal) || clean.StartsWith(@"\\?\", StringComparison.Ordinal))
            clean = clean.Substring(4);
        if (!clean.StartsWith(@"\Device\", StringComparison.OrdinalIgnoreCase))
            return clean;

        if (TryMapDevicePath(clean, refresh: false, out var mapped))
            return mapped;
        if (TryMapDevicePath(clean, refresh: true, out mapped))
            return mapped;
        return clean;
    }

    private static bool TryMapDevicePath(string devicePath, bool refresh, out string win32Path)
    {
        Dictionary<string, string> map;
        lock (_driveLock)
        {
            if (_deviceMap is null || refresh)
            {
                var next = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
                var sb = new StringBuilder(512);
                for (var c = 'A'; c <= 'Z'; c++)
                {
                    var drive = $"{c}:";
                    sb.Clear();
                    if (NativeMethods.QueryDosDeviceW(drive, sb, sb.Capacity) > 0)
                    {
                        var target = sb.ToString();
                        var nul = target.IndexOf('\0');
                        if (nul >= 0) target = target[..nul];
                        if (!string.IsNullOrEmpty(target))
                            next[target] = drive;
                    }
                }
                _deviceMap = next;
            }
            map = _deviceMap;
        }

        foreach (var (dev, drive) in map)
        {
            if (devicePath.Equals(dev, StringComparison.OrdinalIgnoreCase))
            {
                win32Path = drive;
                return true;
            }
            if (devicePath.StartsWith(dev, StringComparison.OrdinalIgnoreCase)
                && devicePath.Length > dev.Length
                && devicePath[dev.Length] == '\\')
            {
                win32Path = drive + devicePath.Substring(dev.Length);
                return true;
            }
        }
        win32Path = devicePath;
        return false;
    }

    public void Refresh()
    {
        var alive = new Dictionary<int, string>();
        var h = NativeMethods.CreateToolhelp32Snapshot(NativeMethods.TH32CS_SNAPPROCESS, 0);
        if (h == IntPtr.Zero || h == (IntPtr)(-1))
        {
            LastDiagnostic = $"CreateToolhelp32Snapshot failed, err={Marshal.GetLastWin32Error()}";
            return;
        }
        try
        {
            var e = new NativeMethods.PROCESSENTRY32W { dwSize = (uint)Marshal.SizeOf<NativeMethods.PROCESSENTRY32W>() };
            if (!NativeMethods.Process32FirstW(h, ref e))
            {
                LastDiagnostic = $"Process32FirstW failed, err={Marshal.GetLastWin32Error()} (dwSize={e.dwSize})";
                return;
            }
            do
            {
                alive[(int)e.th32ProcessID] = e.szExeFile;
            } while (NativeMethods.Process32NextW(h, ref e));
            LastDiagnostic = $"snapshot ok: {alive.Count} processes";
            _lastAlive = alive;
        }
        finally
        {
            NativeMethods.CloseHandle(h);
        }

        var now = DateTimeOffset.UtcNow.ToUnixTimeSeconds();
        foreach (var pid in _paths.Keys)
        {
            if (alive.ContainsKey(pid))
            {
                _exited.TryRemove(pid, out _);
                continue;
            }
            if (!_exited.TryGetValue(pid, out var expireAt))
            {
                _exited[pid] = now + ExitRetentionSeconds;
                continue;
            }
            if (now >= expireAt)
            {
                _paths.TryRemove(pid, out _);
                _attempts.TryRemove(pid, out _);
                _exited.TryRemove(pid, out _);
            }
        }

        foreach (var (pid, exe) in alive)
        {
            if (pid == 0 || pid == 4)
            {
                _paths[pid] = "name:System";
                _attempts[pid] = MaxResolveAttempts;
                continue;
            }
            if (_paths.TryGetValue(pid, out var known))
            {
                // Detect PID reuse when the live executable filename no longer matches the cached path.
                var knownExe = known.StartsWith("name:", StringComparison.Ordinal)
                    ? known.AsSpan(5)
                    : Path.GetFileName(known.AsSpan());
                if (!string.IsNullOrWhiteSpace(exe) && !knownExe.Equals(exe.AsSpan(), StringComparison.OrdinalIgnoreCase))
                {
                    _paths.TryRemove(pid, out _);
                    _attempts.TryRemove(pid, out _);
                    _exited.TryRemove(pid, out _);
                    TryResolve(pid, exe);
                    continue;
                }
                // Retry the full-path resolution for entries sitting on the name fallback.
                if (known.StartsWith("name:", StringComparison.Ordinal) && _attempts.GetValueOrDefault(pid) < MaxResolveAttempts)
                    TryResolve(pid, exe);
                continue;
            }
            TryResolve(pid, exe);
        }
    }

    private string? QueryProcessPath(int pid)
    {
        var sb = new StringBuilder(1024);
        int size = sb.Capacity;
        var h = NativeMethods.OpenProcess(NativeMethods.PROCESS_QUERY_LIMITED_INFORMATION, false, pid);
        if (h == IntPtr.Zero)
        {
            LastOpenError = Marshal.GetLastWin32Error();
            return null;
        }
        try
        {
            if (NativeMethods.QueryFullProcessImageNameW(h, 0, sb, ref size))
                return sb.ToString();
            LastQueryError = Marshal.GetLastWin32Error();
            return null;
        }
        finally
        {
            NativeMethods.CloseHandle(h);
        }
    }

    private void TryResolve(int pid, string exeName)
    {
        var full = QueryProcessPath(pid);
        if (full != null)
        {
            _paths[pid] = full;
            _attempts[pid] = MaxResolveAttempts;
        }
        else
        {
            var n = _attempts.GetValueOrDefault(pid) + 1;
            _attempts[pid] = n;
            // Immediately record the snapshot exe name on attempt 1 so protected
            // system/Store processes are never misattributed as unknown while
            // still retrying full-path resolution on subsequent refreshes.
            if (!string.IsNullOrWhiteSpace(exeName))
                _paths[pid] = "name:" + exeName;
        }
    }
}
