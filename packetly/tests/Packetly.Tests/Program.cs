using System.Net;
using System.Text.Json;
using Packetly.Api;
using Packetly.Core;
using Packetly.Storage;

int passed = 0;
int failed = 0;

void Check(string name, Action body)
{
    try
    {
        body();
        Console.WriteLine($"[PASS] {name}");
        passed++;
    }
    catch (Exception ex)
    {
        Console.Error.WriteLine($"[FAIL] {name}: {ex.Message}");
        failed++;
    }
}

void AssertTrue(bool cond, string msg)
{
    if (!cond) throw new InvalidOperationException(msg);
}

void AssertEqual<T>(T actual, T expected, string label)
{
    if (!EqualityComparer<T>.Default.Equals(actual, expected))
        throw new InvalidOperationException($"{label}: expected '{expected}', got '{actual}'");
}

static void WithTempDb(Action<Db> act)
{
    var dir = Path.Combine(Path.GetTempPath(), $"packetly-test-{Guid.NewGuid():N}");
    Directory.CreateDirectory(dir);
    var path = Path.Combine(dir, "test.db");
    try
    {
        using var db = new Db(path);
        act(db);
    }
    finally
    {
        try { Directory.Delete(dir, recursive: true); } catch { }
    }
}

Check("Db.LanWanTotals classifies IPv4 and IPv6 LAN vs WAN accurately", () =>
{
    WithTempDb(db =>
    {
        long ts = 1_700_000_100;
        int appId = db.FindOrInsertApp(@"C:\Test\app.exe", "app.exe", ts);
        var rows = new List<(int AppId, byte[] Host, int Port, int Proto, long In, long Out)>
        {
            // LAN (v4 + v6)
            (appId, IPAddress.Parse("192.168.1.5").GetAddressBytes(), 443, 6, 100, 10),
            (appId, IPAddress.Parse("10.0.0.1").GetAddressBytes(), 443, 6, 200, 20),
            (appId, IPAddress.Parse("172.16.5.1").GetAddressBytes(), 443, 6, 300, 30),
            (appId, IPAddress.Parse("169.254.1.1").GetAddressBytes(), 5353, 17, 400, 40),
            (appId, IPAddress.Parse("fe80::1").GetAddressBytes(), 5353, 17, 500, 50),
            (appId, IPAddress.Parse("fd12::1").GetAddressBytes(), 443, 6, 600, 60),
            (appId, IPAddress.Parse("::1").GetAddressBytes(), 80, 6, 700, 70),
            // WAN (v4 + v6)
            (appId, IPAddress.Parse("8.8.8.8").GetAddressBytes(), 443, 6, 1000, 100),
            (appId, IPAddress.Parse("1.1.1.1").GetAddressBytes(), 53, 17, 2000, 200),
            (appId, IPAddress.Parse("172.32.0.1").GetAddressBytes(), 443, 6, 3000, 300),
            (appId, IPAddress.Parse("2606:4700::1").GetAddressBytes(), 443, 6, 4000, 400),
        };
        db.InsertBuckets("traffic_1s", ts, rows);

        var (lanIn, lanOut, wanIn, wanOut) = db.LanWanTotals("traffic_1s", ts - 10, ts + 10);
        AssertEqual(lanIn, 2800L, "lanIn");
        AssertEqual(lanOut, 280L, "lanOut");
        AssertEqual(wanIn, 10000L, "wanIn");
        AssertEqual(wanOut, 1000L, "wanOut");
    });
});

Check("Aggregator.RollTier respects 5s grace lag and is idempotent", () =>
{
    WithTempDb(db =>
    {
        long baseMin = 1_700_000_040; // exact multiple of 60
        AssertEqual(baseMin % 60L, 0L, "baseMin % 60");
        db.SetMetaLong("rollup_60s_wm", baseMin - 60);
        db.SetMetaLong("rollup_3600s_wm", baseMin - 3600);
        db.SetMetaLong("rollup_86400s_wm", baseMin - 86400);

        int appId = db.FindOrInsertApp(@"C:\Test\agg.exe", "agg.exe", baseMin);
        var host = IPAddress.Parse("1.1.1.1").GetAddressBytes();
        db.InsertBuckets("traffic_1s", baseMin - 1, new[] { (appId, host, 443, 6, 512L, 128L) });

        var agg = new Aggregator(db);
        // At baseMin + 2, 5s grace keeps completeTo at baseMin - 60 (minute not settled yet)
        agg.RunCycle(baseMin + 2);
        AssertEqual(db.GetMetaLong("rollup_60s_wm", 0), baseMin - 60, "wm before grace");
        AssertEqual(db.RowCount("traffic_60s"), 0L, "60s rows before grace");

        // At baseMin + 10, minute [baseMin - 60, baseMin) is settled and rolls up once
        agg.RunCycle(baseMin + 10);
        AssertEqual(db.GetMetaLong("rollup_60s_wm", 0), baseMin, "wm after grace");
        AssertEqual(db.RowCount("traffic_60s"), 1L, "60s rows after grace");

        // Re-running is idempotent
        agg.RunCycle(baseMin + 11);
        AssertEqual(db.RowCount("traffic_60s"), 1L, "60s rows idempotent");
    });
});

Check("AppApi.SelectTier selects age-aware rollup tiers", () =>
{
    long now = 1_800_000_000;
    AssertEqual(AppApi.SelectTier(now - 3600, now, now).Table, "traffic_1s", "recent 1h");
    AssertEqual(AppApi.SelectTier(now - 3 * 86400, now - 3 * 86400 + 3600, now).Table, "traffic_60s", "3d-old 1h");
    AssertEqual(AppApi.SelectTier(now - 90 * 86400, now - 88 * 86400, now).Table, "traffic_3600s", "90d-old 2d");
    AssertEqual(AppApi.SelectTier(now - 500 * 86400, now - 498 * 86400, now).Table, "traffic_86400s", "500d-old 2d");
});

Check("Db.EventExistsSince isolates daily/weekly/monthly quota periods", () =>
{
    WithTempDb(db =>
    {
        long now = 1_700_000_100;
        int appId = db.FindOrInsertApp(@"C:\Test\q.exe", "q.exe", now);
        var data = JsonSerializer.Serialize(new { period = "daily", threshold = 75, used = 800, limit = 1000 });
        db.AddEvent(now, Db.EvQuota75, appId, data);

        AssertTrue(db.EventExistsSince(Db.EvQuota75, appId, now - 60, "daily"), "daily should exist");
        AssertTrue(!db.EventExistsSince(Db.EvQuota75, appId, now - 60, "weekly"), "weekly must not be suppressed");
        AssertTrue(!db.EventExistsSince(Db.EvQuota75, appId, now - 60, "monthly"), "monthly must not be suppressed");
    });
});

Check("AlertEngine metadata cleaners preserve publisher spaces and trim version suffixes", () =>
{
    AssertEqual(AlertEngine.CleanPublisher("  Microsoft Corporation  "), "Microsoft Corporation", "publisher");
    AssertEqual(AlertEngine.CleanVersion("1.8.5 deadbeef"), "1.8.5", "version");
});

Check("TrafficWriter.IsLikelyRelayCopy keeps distinct CDN flows and drops duplicates", () =>
{
    AssertTrue(TrafficWriter.IsLikelyRelayCopy(4096, 0, 4096, 0), "exact relay copy");
    AssertTrue(TrafficWriter.IsLikelyRelayCopy(1050, 0, 1000, 0), "within 10% tolerance");
    AssertTrue(!TrafficWriter.IsLikelyRelayCopy(0, 4096, 4096, 0), "different direction");
    AssertTrue(!TrafficWriter.IsLikelyRelayCopy(50000, 0, 1000, 0), "different size");
});

Check("GeoIpJob.TryParseProxy validates proxy strings and blocks injection", () =>
{
    AssertTrue(GeoIpJob.TryParseProxy(null, out var h0, out var p0) && h0 == "127.0.0.1" && p0 == 10808, "default proxy");
    AssertTrue(GeoIpJob.TryParseProxy("socks5://127.0.0.1:9050", out var h1, out var p1) && h1 == "127.0.0.1" && p1 == 9050, "socks5 url");
    AssertTrue(!GeoIpJob.TryParseProxy("127.0.0.1:10808 --output evil", out _, out _), "rejects spaces/flags");
    AssertTrue(!GeoIpJob.TryParseProxy("-evil:10808", out _, out _), "rejects leading dash");
    AssertTrue(!GeoIpJob.TryParseProxy("127.0.0.1:99999", out _, out _), "rejects invalid port");
});

Check("HostGrouping handles local IPs and registrable domains", () =>
{
    AssertTrue(HostGrouping.IsLocalIp(IPAddress.Parse("192.168.0.1")), "192.168.0.1");
    AssertTrue(HostGrouping.IsLocalIp(IPAddress.Parse("fd00::1")), "fd00::1");
    AssertTrue(!HostGrouping.IsLocalIp(IPAddress.Parse("1.1.1.1")), "1.1.1.1");
    AssertEqual(HostGrouping.GroupForHost("static.bbc.co.uk", "151.101.0.81"), "bbc.co.uk", "2-part tld");
});

Console.WriteLine($"\nSummary: {passed} passed, {failed} failed.");
return failed == 0 ? 0 : 1;
