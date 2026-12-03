using System.Diagnostics;
using System.Text.Json;
using Packetly.Storage;

namespace Packetly.Core;

/// <summary>
/// Period boundaries in local time: daily = local midnight, weekly = Monday
/// 00:00 local, monthly = 1st 00:00 local. Returns the UTC epoch second of
/// the boundary.
/// </summary>
public static class Periods
{
    public static readonly string[] Valid = { "daily", "weekly", "monthly" };

    public static long StartUtc(string period, DateTimeOffset? atUtc = null) => period switch
    {
        "daily" => StartUtc(atUtc, d => d.Date),
        "weekly" => StartUtc(atUtc, d => d.Date.AddDays(-(((int)d.DayOfWeek - (int)DayOfWeek.Monday + 7) % 7))),
        "monthly" => StartUtc(atUtc, d => new DateTime(d.Year, d.Month, 1)),
        _ => throw new ArgumentException($"unknown period '{period}'", nameof(period)),
    };

    private static long StartUtc(DateTimeOffset? atUtc, Func<DateTimeOffset, DateTimeOffset> floor)
    {
        var tz = TimeZoneInfo.Local;
        var local = TimeZoneInfo.ConvertTime(atUtc ?? DateTimeOffset.UtcNow, tz);
        var boundaryLocal = floor(local).DateTime;
        var dtUnspecified = DateTime.SpecifyKind(boundaryLocal, DateTimeKind.Unspecified);
        if (tz.IsInvalidTime(dtUnspecified))
            dtUnspecified = dtUnspecified.AddHours(1);
        var dto = new DateTimeOffset(dtUnspecified, tz.GetUtcOffset(dtUnspecified));
        return dto.ToUnixTimeSeconds();
    }
}

/// <summary>
/// Raises events into the events table:
///   - First network activity for newly discovered apps
///   - Quota threshold crossings (75 % / 90 % / 100 %) deduped per period
///   - Application info monitor: version, executable binary, and publisher changes
/// </summary>
internal sealed class AlertEngine
{
    private static readonly (double Ratio, int Type)[] Thresholds = { (0.75, Db.EvQuota75), (0.9, Db.EvQuota90), (1.0, Db.EvQuota100) };
    private readonly Db _db;
    private readonly Action<string, string>? _notify;
    private long _lastAppScanUtc;
    private long _lastNotifyUtc;

    public AlertEngine(Db db, Action<string, string>? notify = null)
    {
        _db = db;
        _notify = notify;
    }

    public void RunCycle(long nowUtc)
    {
        CheckQuotas(nowUtc);
        if (nowUtc - _lastAppScanUtc >= 120)
        {
            _lastAppScanUtc = nowUtc;
            CheckAppChanges(nowUtc);
        }
    }

    private void CheckQuotas(long nowUtc)
    {
        var quotas = _db.GetQuotas();
        if (quotas.Count == 0) return;

        var usageCache = new Dictionary<string, (long Start, Dictionary<int, long> Usage, long Total)>(StringComparer.Ordinal);
        foreach (var (appId, period, limit) in quotas)
        {
            if (limit <= 0) continue;
            if (appId != null && _db.IsAppMuted(appId.Value)) continue;
            if (!usageCache.TryGetValue(period, out var entry))
            {
                var start = Periods.StartUtc(period);
                var usage = _db.UsageByAppSince(start);
                long total = 0;
                foreach (var v in usage.Values) total += v;
                entry = (start, usage, total);
                usageCache[period] = entry;
            }

            long used = appId == null
                ? entry.Total
                : entry.Usage.TryGetValue((int)appId, out var u) ? u : 0;

            foreach (var (ratio, type) in Thresholds)
            {
                if (used < ratio * limit) continue;
                if (_db.EventExistsSince(type, appId, entry.Start, period)) continue;
                var data = JsonSerializer.Serialize(new { period, threshold = (int)(ratio * 100), used, limit });
                _db.AddEvent(nowUtc, type, appId, data);
                var label = appId == null ? "All apps" : (_db.GetAppName((int)appId.Value) ?? $"app {appId}");
                MaybeNotify("Packetly quota alert", $"{label} reached {(int)(ratio * 100)}% of its {period} quota.", nowUtc);
            }
        }
    }

    private void CheckAppChanges(long nowUtc)
    {
        foreach (var (id, path, name, oldPub, oldVer, oldSize, oldMtime) in _db.GetMonitoredApps(500))
        {
            if (string.IsNullOrEmpty(path)) continue;
            var meta = ReadExeMeta(path);
            if (meta == null) continue;
            var (curVer, curPub, curSize, curMtime) = meta.Value;

            // First-time baseline seed for existing rows after upgrade: store quietly without spamming alerts.
            if (oldSize == null && oldMtime == null && string.IsNullOrEmpty(oldVer))
            {
                _db.UpdateAppMetadata(id, curVer, curPub, curSize, curMtime);
                continue;
            }

            var displayName = string.IsNullOrWhiteSpace(name) ? Path.GetFileName(path) : name;
            bool versionChanged = !string.IsNullOrEmpty(oldVer)
                && !string.IsNullOrEmpty(curVer)
                && !string.Equals(oldVer, curVer, StringComparison.OrdinalIgnoreCase);
            bool binaryChanged = (oldSize.HasValue && oldSize.Value != curSize)
                || (oldMtime.HasValue && oldMtime.Value != curMtime);
            bool publisherChanged = !string.IsNullOrEmpty(oldPub)
                && !string.IsNullOrEmpty(curPub)
                && !string.Equals(oldPub, curPub, StringComparison.OrdinalIgnoreCase);

            bool muted = _db.IsAppMuted(id);
            if (!muted)
            {
                if (versionChanged)
                {
                    var data = JsonSerializer.Serialize(new
                    {
                        path,
                        name = displayName,
                        oldVersion = oldVer,
                        newVersion = curVer,
                        publisher = curPub ?? oldPub,
                    });
                    _db.AddEvent(nowUtc, Db.EvAppVersionChanged, id, data);
                    MaybeNotify($"{displayName} updated", $"Version changed {oldVer} -> {curVer}.", nowUtc);
                }
                else if (binaryChanged)
                {
                    var data = JsonSerializer.Serialize(new
                    {
                        path,
                        name = displayName,
                        version = curVer ?? oldVer,
                        oldSize,
                        newSize = curSize,
                        publisher = curPub ?? oldPub,
                    });
                    _db.AddEvent(nowUtc, Db.EvAppExeChanged, id, data);
                    MaybeNotify($"{displayName} modified", "Executable binary changed on disk.", nowUtc);
                }

                if (publisherChanged)
                {
                    var data = JsonSerializer.Serialize(new
                    {
                        path,
                        name = displayName,
                        oldPublisher = oldPub,
                        newPublisher = curPub,
                    });
                    _db.AddEvent(nowUtc, Db.EvAppPublisherChanged, id, data);
                    MaybeNotify($"{displayName} publisher changed", $"{oldPub} -> {curPub}.", nowUtc);
                }
            }

            if (versionChanged || binaryChanged || publisherChanged
                || (string.IsNullOrEmpty(oldVer) && !string.IsNullOrEmpty(curVer))
                || (string.IsNullOrEmpty(oldPub) && !string.IsNullOrEmpty(curPub)))
            {
                _db.UpdateAppMetadata(id, curVer ?? oldVer, curPub ?? oldPub, curSize, curMtime);
            }
        }
    }

    public void OnAppCreated(long appId, string path)
    {
        string? version = null;
        string? publisher = null;
        if (!string.IsNullOrEmpty(path) && !HostGrouping.IsPseudoPath(path))
        {
            var meta = ReadExeMeta(path);
            if (meta != null)
            {
                version = meta.Value.Version;
                publisher = meta.Value.Publisher;
                _db.UpdateAppMetadata(appId, version, publisher, meta.Value.FileSize, meta.Value.FileMtime);
            }
        }
        var data = JsonSerializer.Serialize(new
        {
            path,
            name = HostGrouping.AppDisplayName(path),
            version,
            publisher,
        });
        var now = DateTimeOffset.UtcNow.ToUnixTimeSeconds();
        _db.AddEvent(now, Db.EvNewApp, appId, data);
        if (!HostGrouping.IsPseudoPath(path))
            MaybeNotify($"New app: {HostGrouping.AppDisplayName(path)}", "Accessed the network for the first time.", now);
    }

    private void MaybeNotify(string title, string body, long nowUtc)
    {
        if (_notify == null || _db.GetMetaLong("notify_enabled", 0) != 1) return;
        var prev = Interlocked.Read(ref _lastNotifyUtc);
        if (nowUtc - prev < 10) return;
        if (Interlocked.CompareExchange(ref _lastNotifyUtc, nowUtc, prev) == prev)
            _notify(title, body);
    }

    private static (string? Version, string? Publisher, long FileSize, long FileMtime)? ReadExeMeta(string path)
    {
        try
        {
            if (!File.Exists(path)) return null;
            var fi = new FileInfo(path);
            long size = fi.Length;
            long mtime = new DateTimeOffset(fi.LastWriteTimeUtc, TimeSpan.Zero).ToUnixTimeSeconds();
            string? ver = null;
            string? pub = null;
            try
            {
                var vi = FileVersionInfo.GetVersionInfo(path);
                ver = CleanVersion(vi.ProductVersion) ?? CleanVersion(vi.FileVersion);
                pub = CleanPublisher(vi.CompanyName);
            }
            catch { /* unreadable version resource */ }
            return (ver, pub, size, mtime);
        }
        catch
        {
            return null;
        }
    }

    internal static string? CleanVersion(string? raw)
    {
        if (string.IsNullOrWhiteSpace(raw)) return null;
        var s = raw.Trim();
        // Strip trailing commit hashes or whitespace noise sometimes appended to ProductVersion
        var sp = s.IndexOf(' ');
        if (sp > 0) s = s[..sp].Trim();
        return s.Length > 0 ? s : null;
    }

    internal static string? CleanPublisher(string? raw)
    {
        if (string.IsNullOrWhiteSpace(raw)) return null;
        var s = raw.Trim();
        return s.Length > 0 ? s : null;
    }
}
