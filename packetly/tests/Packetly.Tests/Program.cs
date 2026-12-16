using System.Net;
using System.Text;
using System.Text.Json;
using Packetly.Api;
using Packetly.Collectors;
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

Check("DnsEventParser and PassiveDnsCache parse IPv4/IPv6 results and ignore type integers", () =>
{
    var ips = DnsEventParser.ParseResults("cdn.example.com.", "type: 5 edge.example.com;93.184.216.34;2606:4700::1;127.0.0.1;");
    AssertEqual(ips.Count, 2, "parsed valid ip count");
    AssertEqual(ips[0].ToString(), "93.184.216.34", "ipv4 parsed");
    AssertEqual(ips[1].ToString(), "2606:4700::1", "ipv6 parsed");

    var cache = new PassiveDnsCache(maxEntries: 64);
    cache.Record("CDN.Example.COM.", "type: 1;93.184.216.34;", 1_700_000_000);
    AssertTrue(cache.TryGetDomain(IPAddress.Parse("93.184.216.34").GetAddressBytes(), out var dom, 1_700_000_010), "cache hit");
    AssertEqual(dom, "cdn.example.com", "normalized domain");
    var pending = cache.DrainPending();
    AssertEqual(pending.Count, 1, "pending drain count");
    AssertEqual(cache.DrainPending().Count, 0, "pending cleared");
});

Check("TrafficRing recovers cleanly after backward clock jump > 30s", () =>
{
    var ring = new TrafficRing(300);
    ring.Add(2000, 123, "1.1.1.1", 443, 6, 100, 50);
    ring.Add(1000, 123, "1.1.1.1", 443, 6, 200, 60);
    ring.AdvanceTo(1005);
    var closed = ring.DrainClosed();
    AssertTrue(closed.Count >= 2, "expected closed buckets for both 2000 and 1000");
    AssertTrue(closed.Any(b => b.Ts == 2000), "pre-jump bucket preserved");
    AssertTrue(closed.Any(b => b.Ts == 1000), "post-jump bucket settled and drained");
});

Check("ProcessTracker DevicePathToWin32 and OnProcessStart handle synthetic paths", () =>
{
    AssertEqual(ProcessTracker.DevicePathToWin32(@"\??\C:\Windows\System32\svchost.exe"), @"C:\Windows\System32\svchost.exe", "nt prefix trimmed");
    var tracker = new ProcessTracker();
    tracker.OnProcessStart(999_991, @"C:\Program Files\Demo\demo.exe");
    AssertEqual(tracker.GetPath(999_991), @"C:\Program Files\Demo\demo.exe", "process start recorded");
    tracker.OnProcessStop(999_991, 1_700_000_000);
    AssertEqual(tracker.GetPath(999_991), @"C:\Program Files\Demo\demo.exe", "exit retained briefly");
    tracker.OnProcessStart(999_991, @"C:\Other\reused.exe");
    AssertEqual(tracker.GetPath(999_991), @"C:\Other\reused.exe", "reused PID updates path");
});

Check("MmdbReader reads synthetic IPv4-in-IPv6 and IPv6 records with pointers", () =>
{
    var mmdbBytes = BuildTestMmdb();
    var reader = MmdbReader.FromBytes(mmdbBytes);
    AssertEqual(reader.IpVersion, 6, "ip_version");
    AssertEqual(reader.LookupCountry(IPAddress.Parse("1.1.1.1")), "AU", "v4 lookup");
    AssertEqual(reader.LookupCountry(IPAddress.Parse("2606:4700::1")), "US", "v6 lookup");
    AssertEqual(reader.LookupCountry(IPAddress.Parse("8.8.8.8")), null, "miss returns null");
});

Check("Db WAL reader pool handles concurrent reads/writes and Compact", () =>
{
    WithTempDb(db =>
    {
        long ts = 1_700_000_100;
        int appId = db.FindOrInsertApp(@"C:\Test\wal.exe", "wal.exe", ts);
        var host = IPAddress.Parse("93.184.216.34").GetAddressBytes();
        db.ClaimHostsBatch(new[] { host }, ts);
        db.UpsertHostnamesBatch(new[] { (host, "example.com", ts) });
        AssertEqual(db.GetHostname(host), "example.com", "batch hostname upsert");

        Exception? concErr = null;
        var cts = new CancellationTokenSource(TimeSpan.FromMilliseconds(250));
        var tasks = new List<Task>
        {
            Task.Run(() =>
            {
                try
                {
                    int i = 0;
                    while (!cts.IsCancellationRequested)
                    {
                        db.InsertBuckets("traffic_1s", ts + (i++ % 10), new[] { (appId, host, 443, 6, 100L, 50L) });
                    }
                }
                catch (Exception ex) { concErr = ex; }
            })
        };
        for (int r = 0; r < 3; r++)
        {
            tasks.Add(Task.Run(() =>
            {
                try
                {
                    while (!cts.IsCancellationRequested)
                    {
                        _ = db.SeriesTotals("traffic_1s", ts - 10, ts + 20);
                        _ = db.TopHosts("traffic_1s", ts - 10, ts + 20, 10);
                    }
                }
                catch (Exception ex) { concErr = ex; }
            }));
        }
        Task.WaitAll(tasks.ToArray());
        if (concErr != null) throw concErr;

        var (_, _, afterDb, afterWal) = db.Compact(vacuum: true);
        AssertTrue(afterDb > 0, "compacted db exists");
        AssertEqual(afterWal, 0L, "wal truncated after vacuum");
    });
});

Check("Db muted apps and AlertEngine mute/notification gating work cleanly", () =>
{
    WithTempDb(db =>
    {
        long now = DateTimeOffset.UtcNow.ToUnixTimeSeconds();
        int mutedApp = db.FindOrInsertApp(@"C:\Test\noisy.exe", "noisy.exe", now);
        int activeApp = db.FindOrInsertApp(@"C:\Test\active.exe", "active.exe", now);
        db.SetQuota(mutedApp, "daily", 100);
        db.SetQuota(activeApp, "daily", 100);

        var host = IPAddress.Parse("1.1.1.1").GetAddressBytes();
        db.InsertBuckets("traffic_1s", now - 2, new[]
        {
            (mutedApp, host, 443, 6, 500L, 50L),
            (activeApp, host, 443, 6, 500L, 50L),
        });

        db.SetAppMuted(mutedApp, true, now);
        AssertTrue(db.IsAppMuted(mutedApp), "mutedApp should be muted");
        AssertTrue(!db.IsAppMuted(activeApp), "activeApp should not be muted");
        AssertTrue(db.GetMutedAppIds().Contains(mutedApp), "GetMutedAppIds includes mutedApp");

        var notifications = new List<(string Title, string Body)>();
        db.SetMetaLong("notify_enabled", 1);
        var engine = new AlertEngine(db, (t, b) => notifications.Add((t, b)));
        engine.RunCycle(now);

        AssertTrue(!db.EventExistsSince(Db.EvQuota75, mutedApp, now - 60, "daily"), "muted app quota alert must be suppressed");
        AssertTrue(db.EventExistsSince(Db.EvQuota75, activeApp, now - 60, "daily"), "unmuted app quota alert must fire");
        AssertEqual(notifications.Count, 1, "rate-limited notification count");

        db.SetAppMuted(mutedApp, false, now + 1);
        AssertTrue(!db.IsAppMuted(mutedApp), "unmuting clears muted state");
    });
});

Check("EtwNetworkCollector.TryParseEndpoints maps TCP Recv remote correctly and skips self-loopback", () =>
{
    static byte[] MakeV4(int pid, uint size, string daddr, string saddr, ushort dport, ushort sport)
    {
        var buf = new byte[20];
        BitConverter.GetBytes(pid).CopyTo(buf, 0);
        BitConverter.GetBytes(size).CopyTo(buf, 4);
        IPAddress.Parse(daddr).GetAddressBytes().CopyTo(buf, 8);
        IPAddress.Parse(saddr).GetAddressBytes().CopyTo(buf, 12);
        buf[16] = (byte)(dport >> 8); buf[17] = (byte)(dport & 0xFF);
        buf[18] = (byte)(sport >> 8); buf[19] = (byte)(sport & 0xFF);
        return buf;
    }

    static byte[] MakeV6(int pid, uint size, string daddr, string saddr, ushort dport, ushort sport)
    {
        var buf = new byte[44];
        BitConverter.GetBytes(pid).CopyTo(buf, 0);
        BitConverter.GetBytes(size).CopyTo(buf, 4);
        IPAddress.Parse(daddr).GetAddressBytes().CopyTo(buf, 8);
        IPAddress.Parse(saddr).GetAddressBytes().CopyTo(buf, 24);
        buf[40] = (byte)(dport >> 8); buf[41] = (byte)(dport & 0xFF);
        buf[42] = (byte)(sport >> 8); buf[43] = (byte)(sport & 0xFF);
        return buf;
    }

    // 1. IPv4 TCP Send: remote is daddr:dport
    var tcpSendV4 = MakeV4(1234, 4096, "172.67.174.116", "192.168.1.3", 443, 54321);
    AssertTrue(EtwNetworkCollector.TryParseEndpoints(tcpSendV4, true, true, 6, out var pid, out var sz, out var rem, out var port), "tcpSendV4 parsed");
    AssertEqual(pid, 1234, "tcpSendV4 pid");
    AssertEqual(sz, 4096L, "tcpSendV4 size");
    AssertEqual(rem.ToString(), "172.67.174.116", "tcpSendV4 remote");
    AssertEqual(port, 443, "tcpSendV4 port");

    // 2. IPv4 TCP Recv: Windows tcpip.sys keeps remote in daddr:dport and local in saddr:sport
    var tcpRecvV4 = MakeV4(1234, 8192, "172.67.174.116", "192.168.1.3", 443, 54321);
    AssertTrue(EtwNetworkCollector.TryParseEndpoints(tcpRecvV4, true, false, 6, out _, out _, out rem, out port), "tcpRecvV4 parsed");
    AssertEqual(rem.ToString(), "172.67.174.116", "tcpRecvV4 remote must be WAN server, not local NIC");
    AssertEqual(port, 443, "tcpRecvV4 remote port must be 443");

    // 3. IPv6 TCP Recv: remote is daddr:dport
    var tcpRecvV6 = MakeV6(2222, 2048, "2606:4700::1", "fe80::1", 443, 50000);
    AssertTrue(EtwNetworkCollector.TryParseEndpoints(tcpRecvV6, false, false, 6, out _, out _, out rem, out port), "tcpRecvV6 parsed");
    AssertEqual(rem.ToString(), "2606:4700::1", "tcpRecvV6 remote");
    AssertEqual(port, 443, "tcpRecvV6 port");

    // 4. IPv4 UDP Recv: remote sender is saddr:sport
    var udpRecvV4 = MakeV4(3333, 1200, "192.168.1.3", "5.121.102.169", 55555, 443);
    AssertTrue(EtwNetworkCollector.TryParseEndpoints(udpRecvV4, true, false, 17, out _, out _, out rem, out port), "udpRecvV4 parsed");
    AssertEqual(rem.ToString(), "5.121.102.169", "udpRecvV4 remote");
    AssertEqual(port, 443, "udpRecvV4 port");

    // 5. Real LAN UDP Send to router (saddr != daddr) is preserved
    var lanUdp = MakeV4(4444, 64, "192.168.1.1", "192.168.1.3", 53, 61000);
    AssertTrue(EtwNetworkCollector.TryParseEndpoints(lanUdp, true, true, 17, out _, out _, out rem, out port), "lanUdp parsed");
    AssertEqual(rem.ToString(), "192.168.1.1", "lanUdp router");
    AssertEqual(port, 53, "lanUdp port");

    // 6. Same-machine self-to-self IPC (saddr == daddr) is skipped for both v4 and v6
    var selfV4 = MakeV4(5555, 1400, "192.168.1.3", "192.168.1.3", 10001, 62214);
    AssertTrue(!EtwNetworkCollector.TryParseEndpoints(selfV4, true, false, 17, out _, out _, out _, out _), "selfV4 rejected");
    var selfV6 = MakeV6(5555, 1400, "fe80::1", "fe80::1", 10001, 62214);
    AssertTrue(!EtwNetworkCollector.TryParseEndpoints(selfV6, false, true, 6, out _, out _, out _, out _), "selfV6 rejected");
});

Console.WriteLine($"\nSummary: {passed} passed, {failed} failed.");
return failed == 0 ? 0 : 1;

static byte[] BuildTestMmdb()
{
    // Build minimal MaxMind DB v2 with ip_version=6, record_size=24:
    // Routes:
    //   1.1.1.0/24    (::/96 + 0x01010100/24, bit 96..119 = 1.1.1) -> "AU" (direct)
    //   2606:4700::/32 -> "US" (via pointer to "US" iso_code record)
    var nodes = new List<int[]> { new[] { 0, 0 } };
    int EnsureNode(int cur, int bit)
    {
        if (nodes[cur][bit] == 0)
        {
            nodes.Add(new[] { 0, 0 });
            nodes[cur][bit] = nodes.Count - 1;
        }
        return nodes[cur][bit];
    }

    int WalkPrefix(byte[] addr16, int prefixBits)
    {
        int cur = 0;
        for (int i = 0; i < prefixBits - 1; i++)
        {
            int b = (addr16[i >> 3] >> (7 - (i & 7))) & 1;
            cur = EnsureNode(cur, b);
        }
        return cur;
    }

    static byte[] MmdbStr(string s)
    {
        var utf = Encoding.UTF8.GetBytes(s);
        var buf = new List<byte> { (byte)((2 << 5) | utf.Length) };
        buf.AddRange(utf);
        return buf.ToArray();
    }

    static byte[] MmdbMapHeader(int count) => new[] { (byte)((7 << 5) | count) };
    static byte[] MmdbPointer(int offset) => new[] { (byte)((1 << 5) | ((offset >> 8) & 0x7)), (byte)(offset & 0xFF) };

    var dataSec = new List<byte>();
    // Offset 0: { "iso_code": "US" }
    int usCountryOffset = dataSec.Count;
    dataSec.AddRange(MmdbMapHeader(1));
    dataSec.AddRange(MmdbStr("iso_code"));
    dataSec.AddRange(MmdbStr("US"));

    // Offset recUs: { "country": ptr(usCountryOffset) }
    int recUsOffset = dataSec.Count;
    dataSec.AddRange(MmdbMapHeader(1));
    dataSec.AddRange(MmdbStr("country"));
    dataSec.AddRange(MmdbPointer(usCountryOffset));

    // Offset recAu: { "country": { "iso_code": "AU" } }
    int recAuOffset = dataSec.Count;
    dataSec.AddRange(MmdbMapHeader(1));
    dataSec.AddRange(MmdbStr("country"));
    dataSec.AddRange(MmdbMapHeader(1));
    dataSec.AddRange(MmdbStr("iso_code"));
    dataSec.AddRange(MmdbStr("AU"));

    var auAddr = new byte[16];
    auAddr[12] = 1; auAddr[13] = 1; auAddr[14] = 1; auAddr[15] = 0;
    int auLastNode = WalkPrefix(auAddr, 96 + 24);
    int auLastBit = (auAddr[(96 + 23) >> 3] >> (7 - ((96 + 23) & 7))) & 1;

    var usAddr = IPAddress.Parse("2606:4700::").GetAddressBytes();
    int usLastNode = WalkPrefix(usAddr, 32);
    int usLastBit = (usAddr[31 >> 3] >> (7 - (31 & 7))) & 1;

    int nodeCount = nodes.Count;
    nodes[auLastNode][auLastBit] = nodeCount + 16 + recAuOffset;
    nodes[usLastNode][usLastBit] = nodeCount + 16 + recUsOffset;

    var file = new List<byte>();
    for (int n = 0; n < nodeCount; n++)
    {
        for (int b = 0; b < 2; b++)
        {
            int r = nodes[n][b] == 0 ? nodeCount : nodes[n][b];
            file.Add((byte)((r >> 16) & 0xFF));
            file.Add((byte)((r >> 8) & 0xFF));
            file.Add((byte)(r & 0xFF));
        }
    }
    file.AddRange(new byte[16]); // 16-byte separator
    file.AddRange(dataSec);
    file.AddRange(new byte[] { 0xAB, 0xCD, 0xEF });
    file.AddRange(Encoding.ASCII.GetBytes("MaxMind.com"));

    // Metadata map
    static void AddMetaUint(List<byte> buf, string k, int v)
    {
        buf.AddRange(MmdbStr(k));
        var be = new[] { (byte)(v >> 24), (byte)(v >> 16), (byte)(v >> 8), (byte)v };
        buf.Add((byte)((6 << 5) | 4));
        buf.AddRange(be);
    }
    file.AddRange(MmdbMapHeader(4));
    AddMetaUint(file, "node_count", nodeCount);
    AddMetaUint(file, "record_size", 24);
    AddMetaUint(file, "ip_version", 6);
    file.AddRange(MmdbStr("database_type"));
    file.AddRange(MmdbStr("Packetly-Test-MMDB"));

    return file.ToArray();
}
