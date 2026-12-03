using System.Net;
using Packetly.Collectors;
using Packetly.Core;
using Packetly.Storage;
using Microsoft.AspNetCore.Builder;
using Microsoft.AspNetCore.Http;

namespace Packetly.Api;

/// <summary>Shared service references for the API endpoints.</summary>
internal sealed class AppServices
{
    public AppServices(Db db, TrafficWriter writer, ProcessTracker tracker, string collectorMode, bool elevated, string dbPath, AlertEngine alerts, GeoIpJob geoIp)
    {
        Db = db;
        Writer = writer;
        Tracker = tracker;
        CollectorMode = collectorMode;
        Elevated = elevated;
        DbPath = dbPath;
        Alerts = alerts;
        GeoIp = geoIp;
        StartedAt = DateTimeOffset.UtcNow.ToUnixTimeSeconds();
    }

    public Db Db { get; }
    public TrafficWriter Writer { get; }
    public ProcessTracker Tracker { get; }
    public string CollectorMode { get; set; }
    public bool Elevated { get; }
    public string DbPath { get; }
    public AlertEngine Alerts { get; }
    public GeoIpJob GeoIp { get; }
    public long StartedAt { get; }
}

internal sealed class SetQuotaBody
{
    public long? AppId { get; set; }
    public string Period { get; set; } = "daily";
    public long LimitBytes { get; set; }
}

internal sealed class SettingsBody
{
    public bool? Geoip { get; set; }
    public bool? Notifications { get; set; }
}

internal sealed class MuteAppBody
{
    public long AppId { get; set; }
    public bool Muted { get; set; }
}

internal static class AppApi
{
    public static void MapApi(WebApplication app, AppServices svc)
    {
        app.MapGet("/api/status", () =>
        {
            var now = Now();
            var (dbBytes, walBytes, _) = svc.Db.StorageSizes();
            return new
            {
                app = "packetly",
                version = "1.10.0",
                now,
                startedAt = svc.StartedAt,
                uptimeSeconds = now - svc.StartedAt,
                collector = svc.CollectorMode,
                elevated = svc.Elevated,
                processesKnown = svc.Tracker.Count,
                eventsSeen = svc.Writer.EventsSeen,
                dbPath = svc.DbPath,
                dbBytes,
                walBytes,
                rows = new
                {
                    t1s = svc.Db.RowCount("traffic_1s"),
                    t60s = svc.Db.RowCount("traffic_60s"),
                    t3600s = svc.Db.RowCount("traffic_3600s"),
                    t86400s = svc.Db.RowCount("traffic_86400s"),
                },
            };
        });

        // Live per-second series straight from the in-memory ring.
        app.MapGet("/api/live", (int? seconds) =>
        {
            var (points, apps) = svc.Writer.LiveSnapshot(Math.Clamp(seconds ?? 300, 1, 300));
            return new
            {
                now = Now(),
                points = points.Select(p => new[] { p.Ts, p.In, p.Out }),
                apps = apps.Select(a => new { id = a.AppId, name = a.Name, inBytes = a.In, outBytes = a.Out }),
            };
        });

        app.MapGet("/api/traffic", (string? range, long? from, long? to, int? app_id, string? breakdown, string? group) =>
        {
            var now = Now();
            var r = ResolveRange(range, from, to, now, app_id);
            if (r == null) return Results.BadRequest(new { error = "range must be 5m|3h|24h|7d|30d|unlimited|custom (custom requires from)" });

            var (f, t, table, bucket, _) = r.Value;
            group ??= "apps";

            if (group == "type")
            {
                // classify (port, proto) into named traffic types, then aggregate per (ts, type)
                var portRows = svc.Db.SeriesByPort(table, f, t);
                var names = new Dictionary<int, string>
                {
                    [0] = "HTTPS", [1] = "HTTP", [2] = "SSH", [3] = "RDP", [4] = "Other TCP",
                    [5] = "DNS", [6] = "NTP", [7] = "QUIC", [8] = "SSDP", [9] = "mDNS",
                    [10] = "Other UDP", [11] = "Other",
                };
                var acc = new Dictionary<(long Ts, int Type), (long In, long Out)>();
                foreach (var pr in portRows)
                {
                    var typeId = pr.Proto switch
                    {
                        6 => pr.Port switch { 443 => 0, 80 => 1, 22 => 2, 3389 => 3, 53 or 853 => 5, _ => 4 },
                        17 => pr.Port switch { 53 => 5, 123 => 6, 443 => 7, 1900 => 8, 5353 => 9, _ => 10 },
                        _ => 11,
                    };
                    var k = (pr.Ts, typeId);
                    var (i, o) = acc.TryGetValue(k, out var v) ? v : (0L, 0L);
                    acc[k] = (i + pr.In, o + pr.Out);
                }
                var typeRows = acc.OrderBy(kv => kv.Key.Ts)
                    .Select(kv => new[] { kv.Key.Ts, (object)kv.Key.Item2, kv.Value.Item1, kv.Value.Item2 });
                return Results.Json(new
                {
                    range = range ?? "5m", tier = table, bucketSeconds = bucket, from = f, to = t,
                    data = new { rows = typeRows, keyNames = names },
                });
            }

            if (group == "country")
            {
                var regionRows = svc.Db.SeriesByRegion(table, f, t);
                var ids = new Dictionary<string, int>();
                var keyNames = new Dictionary<int, string>();
                var rows = new List<object[]>();
                foreach (var rr in regionRows)
                {
                    var key = (string.IsNullOrEmpty(rr.Region) || rr.Region == "--") ? "??" : rr.Region;
                    if (!ids.TryGetValue(key, out var id))
                    {
                        id = ids.Count;
                        ids[key] = id;
                        keyNames[id] = key == "??" ? "Unknown" : key;
                    }
                    rows.Add(new object[] { rr.Ts, id, rr.In, rr.Out });
                }
                return Results.Json(new
                {
                    range = range ?? "5m", tier = table, bucketSeconds = bucket, from = f, to = t,
                    data = new { rows, keyNames },
                });
            }

            if (group == "lan")
            {
                var totals = svc.Db.LanWanTotals(table, f, t);
                var nowSec = Now();
                var (livePts, _) = svc.Writer.LiveSnapshot(3);
                long liveInBps = 0, liveOutBps = 0;
                foreach (var pt in livePts)
                {
                    if (pt.Ts == nowSec - 1)
                    {
                        liveInBps = pt.In;
                        liveOutBps = pt.Out;
                        break;
                    }
                }
                if (liveInBps == 0 && liveOutBps == 0)
                {
                    foreach (var pt in livePts)
                    {
                        if (pt.Ts == nowSec)
                        {
                            liveInBps = pt.In;
                            liveOutBps = pt.Out;
                            break;
                        }
                    }
                }
                return Results.Json(new
                {
                    range = range ?? "5m", tier = table, bucketSeconds = bucket, from = f, to = t,
                    lanIn = totals.LanIn, lanOut = totals.LanOut,
                    wanIn = totals.WanIn, wanOut = totals.WanOut,
                    liveInBps,
                    liveOutBps,
                });
            }

            var byApp = string.Equals(breakdown, "apps", StringComparison.OrdinalIgnoreCase);
            object payload;
            if (byApp)
            {
                var rows = svc.Db.SeriesByApp(table, f, t, app_id);
                var names = svc.Db.AppsInWindow(table, f, t, 5000).ToDictionary(a => a.Id, a => a.Name);
                payload = new
                {
                    rows = rows.Select(x => new[] { x.Ts, x.AppId, x.In, x.Out }),
                    appNames = names,
                };
            }
            else
            {
                var rows = svc.Db.SeriesTotals(table, f, t, app_id);
                payload = new
                {
                    totals = rows.Select(x => new[] { x.Ts, x.In, x.Out }),
                };
            }
            return Results.Json(new
            {
                range = range ?? "custom",
                tier = table,
                bucketSeconds = bucket,
                from = f,
                to = t,
                app_id,
                data = payload,
            });
        });

        app.MapGet("/api/apps", (string? range, long? from, long? to, int? limit) =>
        {
            var now = Now();
            var r = ResolveRange(range ?? "5m", from, to, now, null);
            if (r == null) return Results.BadRequest(new { error = "invalid range" });
            var (f, t, table, _, _) = r.Value;
            var rows = svc.Db.AppsInWindow(table, f, t, Math.Clamp(limit ?? 200, 1, 2000));
            return Results.Json(new
            {
                from = f,
                to = t,
                tier = table,
                apps = rows.Select(a => new { id = a.Id, name = a.Name, path = a.Path, inBytes = a.In, outBytes = a.Out }),
            });
        });

        app.MapGet("/api/hosts", (string? range, long? from, long? to, int? limit) =>
        {
            var now = Now();
            var r = ResolveRange(range ?? "5m", from, to, now, null);
            if (r == null) return Results.BadRequest(new { error = "invalid range" });
            var (f, t, table, _, _) = r.Value;
            var rows = svc.Db.TopHosts(table, f, t, Math.Clamp(limit ?? 50, 1, 1000));
            return Results.Json(new
            {
                from = f,
                to = t,
                tier = table,
                hosts = rows.Select(h => new { ip = HexToIp(h.Ip), hostname = h.Hostname, region = NormalizeRegion(h.Region), inBytes = h.In, outBytes = h.Out }),
            });
        });

        // ---- app detail (click an app anywhere) ----

        app.MapGet("/api/appinfo", (int app_id, long from, long to) =>
        {
            var app = svc.Db.GetAppById(app_id);
            if (app == null) return Results.NotFound(new { error = "unknown app" });
            var (name, path, dbPublisher) = app.Value;
            var (tier, _) = SelectTier(from, to, Now());

            string? version = null, publisher = dbPublisher;
            try
            {
                if (!string.IsNullOrEmpty(path) && System.IO.File.Exists(path))
                {
                    var vi = System.Diagnostics.FileVersionInfo.GetVersionInfo(path);
                    version = string.IsNullOrEmpty(vi.FileVersion) ? vi.ProductVersion : vi.FileVersion;
                    if (string.IsNullOrEmpty(publisher)) publisher = vi.CompanyName;
                }
            }
            catch { /* exe moved/unreadable - fields stay null */ }

            var (inB, outB) = svc.Db.AppBytesBetween(tier, app_id, from, to);
            var hosts = svc.Db.AppHostsBetween(tier, app_id, from, to, 100)
                .Select(h => new { ip = HexToIp(h.Ip), hostname = h.Hostname, region = NormalizeRegion(h.Region), inBytes = h.In, outBytes = h.Out });
            var appAlerts = svc.Db.GetEventsForApp(app_id, 30)
                .Select(e => new { id = e.Id, ts = e.Ts, type = e.Type, appId = e.AppId, appName = e.AppName, data = e.Data });
            return Results.Json(new
            {
                app_id,
                name = name ?? path ?? $"app {app_id}",
                path,
                publisher,
                version,
                from,
                to,
                inBytes = inB,
                outBytes = outB,
                alertCount = svc.Db.AppAlertCount(app_id),
                hosts,
                alerts = appAlerts,
            });
        });

        app.MapGet("/api/applist", (long from, long to, int? limit) =>
        {
            var (tier, _) = SelectTier(from, to, Now());
            var rows = svc.Db.AppsHostsBetween(tier, from, to, Math.Clamp(limit ?? 100, 1, 500));
            var (totalIn, totalOut) = svc.Db.TotalBytesBetween(tier, from, to);
            return Results.Json(new
            {
                from,
                to,
                tier,
                totalIn,
                totalOut,
                apps = rows.Select(a => new { appId = a.Id, name = a.Name, hostCount = a.HostCount, inBytes = a.In, outBytes = a.Out }),
            });
        });

        // ---- usage, quotas, events ----

        app.MapGet("/api/usage", (string? period, long? from, long? to) =>
        {
            var names = svc.Db.AppNames();
            var now = Now();
            long start;
            long end = to ?? now;
            Dictionary<int, (long In, long Out)> usage;
            string p;
            if (from != null)
            {
                // arbitrary window (5m/3h/24h/7d/30d/all/custom from the UI)
                start = from.Value;
                p = "range";
                var tier = start == 0 ? "traffic_86400s" : SelectTier(start, end, now).Table;
                usage = svc.Db.UsageSplitByApp(tier, start, end);
            }
            else
            {
                p = period switch { "today" => "daily", "week" => "weekly", "month" => "monthly", "daily" => "daily", "weekly" => "weekly", "monthly" => "monthly", _ => "daily" };
                start = Periods.StartUtc(p);
                usage = svc.Db.UsageSplitByApp("traffic_60s", start, null);
            }
            long totalIn = 0, totalOut = 0;
            foreach (var v in usage.Values) { totalIn += v.In; totalOut += v.Out; }
            return Results.Json(new
            {
                period = p,
                start,
                now,
                total = totalIn + totalOut,
                inBytes = totalIn,
                outBytes = totalOut,
                perApp = usage
                    .OrderByDescending(kv => kv.Value.In + kv.Value.Out)
                    .ThenBy(kv => names.GetValueOrDefault(kv.Key, $"app {kv.Key}"), StringComparer.OrdinalIgnoreCase)
                    .ThenBy(kv => kv.Key)
                    .Select(kv => new
                    {
                        appId = kv.Key,
                        name = names.GetValueOrDefault(kv.Key, $"app {kv.Key}"),
                        bytes = kv.Value.In + kv.Value.Out,
                        inBytes = kv.Value.In,
                        outBytes = kv.Value.Out,
                    }),
            });
        });

        app.MapGet("/api/quotas", () =>
        {
            var names = svc.Db.AppNames();
            var now = Now();
            var usageByPeriod = new Dictionary<string, (long Start, Dictionary<int, long> Usage)>(StringComparer.Ordinal);
            var quotas = svc.Db.GetQuotas().Select(q =>
            {
                if (!usageByPeriod.TryGetValue(q.Period, out var entry))
                {
                    var start = Periods.StartUtc(q.Period);
                    entry = (start, svc.Db.UsageByAppSince(start));
                    usageByPeriod[q.Period] = entry;
                }
                var used = q.AppId == null
                    ? entry.Usage.Values.Sum()
                    : entry.Usage.TryGetValue((int)q.AppId, out var u) ? u : 0;
                return new
                {
                    appId = q.AppId,
                    appName = q.AppId == null ? "All apps" : names.GetValueOrDefault((int)q.AppId, $"app {q.AppId}"),
                    period = q.Period,
                    limitBytes = q.LimitBytes,
                    usedBytes = used,
                    ratio = q.LimitBytes > 0 ? (double)used / q.LimitBytes : 0,
                    periodStart = entry.Start,
                };
            }).ToList();
            return Results.Json(new { now, quotas });
        });

        app.MapPost("/api/quotas", (SetQuotaBody b) =>
        {
            if (!Periods.Valid.Contains(b.Period)) return Results.BadRequest(new { error = "period must be daily, weekly or monthly" });
            if (b.LimitBytes <= 0) return Results.BadRequest(new { error = "limitBytes must be positive" });
            svc.Db.SetQuota(b.AppId, b.Period, b.LimitBytes);
            return Results.Json(new { ok = true });
        });

        app.MapDelete("/api/quotas", (long? appId, string? period) =>
        {
            if (string.IsNullOrEmpty(period) || !Periods.Valid.Contains(period)) return Results.BadRequest(new { error = "period must be daily, weekly or monthly" });
            svc.Db.DeleteQuota(appId, period);
            return Results.Json(new { ok = true });
        });

        app.MapGet("/api/events", (int? limit) =>
        {
            var rows = svc.Db.GetEvents(Math.Clamp(limit ?? 500, 1, 1000));
            return Results.Json(new
            {
                now = Now(),
                unseen = svc.Db.UnseenEventCount(),
                seenId = svc.Db.GetMetaLong("events_seen_id", 0),
                events = rows.Select(e => new { id = e.Id, ts = e.Ts, type = e.Type, appId = e.AppId, appName = e.AppName, data = e.Data }),
            });
        });

        app.MapPost("/api/events/seen", () =>
        {
            svc.Db.SetMetaLong("events_seen_id", svc.Db.MaxEventId());
            return Results.Json(new { ok = true });
        });

        // ---- phase 5: app icons, geoip setting ----

        app.MapGet("/api/icon", (HttpContext ctx) =>
        {
            if (!int.TryParse(ctx.Request.Query["app_id"], out var appId)) return Results.BadRequest();
            var png = svc.Db.GetAppIcon(appId);
            if (png == null)
            {
                // Extract on-demand on first request so newly seen or un-backfilled apps
                // get their icon immediately instead of waiting for background backfill.
                var appRow = svc.Db.GetAppById(appId);
                if (appRow != null)
                {
                    png = IconExtractor.TryExtract(svc.Db, appId, appRow.Value.Path);
                    if (png == null)
                    {
                        // Handle name-only rows ("name:foo.exe") and auto-updated apps whose
                        // older versioned exe path was deleted: reuse a sibling row's icon or live path.
                        var (sibIcon, sibPath) = svc.Db.FindSiblingAppIconOrPath(appId, appRow.Value.Name ?? appRow.Value.Path);
                        if (sibIcon != null)
                        {
                            png = sibIcon;
                            try { svc.Db.SetAppIcon(appId, png); } catch { }
                        }
                        else if (sibPath != null)
                        {
                            png = IconExtractor.TryExtract(svc.Db, appId, sibPath);
                        }
                    }
                }
            }
            if (png == null)
            {
                ctx.Response.Headers.CacheControl = "no-cache";
                return Results.NotFound();
            }
            ctx.Response.Headers.CacheControl = "public,max-age=86400";
            return Results.File(png, "image/png");
        });

        app.MapGet("/api/alerts/muted", () => Results.Json(new
        {
            mutedAppIds = svc.Db.GetMutedAppIds().OrderBy(x => x).ToArray(),
        }));

        app.MapPost("/api/alerts/mute", (MuteAppBody b) =>
        {
            if (b.AppId <= 0) return Results.BadRequest(new { error = "appId must be positive" });
            svc.Db.SetAppMuted(b.AppId, b.Muted, Now());
            return Results.Json(new
            {
                ok = true,
                mutedAppIds = svc.Db.GetMutedAppIds().OrderBy(x => x).ToArray(),
            });
        });

        app.MapGet("/api/settings", () =>
        {
            var (dbBytes, walBytes, shmBytes) = svc.Db.StorageSizes();
            var (mmdbLoaded, mmdbPath, mmdbType, mmdbEpoch, mmdbErr) = svc.GeoIp.MmdbInfo();
            return Results.Json(new
            {
                geoip = svc.Db.GetMetaLong("geoip_enabled", 0) == 1,
                notifications = svc.Db.GetMetaLong("notify_enabled", 0) == 1,
                geoipMmdbLoaded = mmdbLoaded,
                geoipMmdbPath = mmdbPath,
                geoipMmdbType = mmdbType,
                geoipMmdbBuildEpoch = mmdbEpoch,
                geoipMmdbError = mmdbErr,
                storage = new
                {
                    dbBytes,
                    walBytes,
                    shmBytes,
                },
            });
        });

        app.MapPost("/api/settings", (SettingsBody b) =>
        {
            if (b.Geoip.HasValue)
                svc.Db.SetMetaLong("geoip_enabled", b.Geoip.Value ? 1 : 0);
            if (b.Notifications.HasValue)
                svc.Db.SetMetaLong("notify_enabled", b.Notifications.Value ? 1 : 0);
            return Results.Json(new { ok = true });
        });

        app.MapPost("/api/settings/geoip-mmdb", () =>
        {
            var (loaded, path, dbType, epoch, err, resetCount) = svc.GeoIp.ReloadMmdb(resetSentinel: true);
            if (loaded)
                _ = Task.Run(async () => { try { await svc.GeoIp.RunCycleAsync(CancellationToken.None); } catch { } });
            return Results.Json(new
            {
                loaded,
                path,
                databaseType = dbType,
                buildEpoch = epoch,
                error = err,
                resetCount,
            });
        });

        app.MapPost("/api/maintenance/compact", (bool? vacuum) =>
        {
            var (beforeDb, beforeWal, afterDb, afterWal) = svc.Db.Compact(vacuum ?? true);
            return Results.Json(new
            {
                ok = true,
                beforeDbBytes = beforeDb,
                beforeWalBytes = beforeWal,
                afterDbBytes = afterDb,
                afterWalBytes = afterWal,
            });
        });
    }

    private static long Now() => DateTimeOffset.UtcNow.ToUnixTimeSeconds();

    private static long ParseTime(string? s, long fallback)
    {
        if (string.IsNullOrWhiteSpace(s)) return fallback;
        if (long.TryParse(s, out var unix)) return unix;
        if (DateTimeOffset.TryParse(s, out var dto)) return dto.ToUnixTimeSeconds();
        return fallback;
    }

    private static string? NormalizeRegion(string? region)
        => string.IsNullOrEmpty(region) || region == "--" ? null : region;

    internal static (string Table, long Bucket) SelectTier(long f, long t, long now)
    {
        if (f > t) (f, t) = (t, f);
        var span = Math.Max(1, t - f);
        var age = Math.Max(0, now - f);
        if (span <= 3L * 3600 && age <= 47L * 3600)
            return ("traffic_1s", 1);
        if (span <= 3L * 86400 && age <= 61L * 86400)
            return ("traffic_60s", 60);
        if (span <= 90L * 86400 && age <= 399L * 86400)
            return ("traffic_3600s", 3600);
        return ("traffic_86400s", 86400);
    }

    private static (long From, long To, string Table, long Bucket, bool UseRing)? ResolveRange(string? range, long? from, long? to, long now, int? appId)
    {
        var t = ParseTime(to == null ? null : to.ToString(), now);
        long f;
        switch (range)
        {
            case "5m":
                // traffic_1s covers 48 h, so the live window comes from the DB
                // too — this keeps breakdown=apps uniform across all ranges.
                return (now - 300, now, "traffic_1s", 1, false);
            case "3h":
                // 1s data (n=10800) got crushed by smoothing and scaled by its
                // own raw burst peak -> flat line. 60s buckets (n=181) keep
                // distinct hills like the reference; 1s stays for 5m.
                return (Math.Min(now - 3L * 3600, t), t, "traffic_60s", 60, false);
            case "24h":
                return (Math.Min(now - 86400, t), t, "traffic_60s", 60, false);
            case "7d":
                return (Math.Min(now - 7L * 86400, t), t, "traffic_60s", 60, false);
            case "30d":
                return (Math.Min(now - 30L * 86400, t), t, "traffic_3600s", 3600, false);
            case "unlimited":
                return (0, t, "traffic_86400s", 86400, false);
            case "custom" when from != null:
                f = ParseTime(from.ToString(), 0);
                if (f > t) (f, t) = (t, f);
                var (table, bucket) = SelectTier(f, t, now);
                return (f, t, table, bucket, false);
            default:
                return null;
        }
    }

    private static string HexToIp(string hex)
    {
        try
        {
            var bytes = Convert.FromHexString(hex);
            return new IPAddress(bytes).ToString();
        }
        catch
        {
            return hex;
        }
    }
}
