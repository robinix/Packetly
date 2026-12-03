using System.Net;
using System.Text;
using System.Text.Json;
using Packetly.Storage;

namespace Packetly.Core;

/// <summary>
/// Country lookup for remote hosts. Supports:
///   1. Zero-network local classification (private/loopback/link-local -> "LAN").
///   2. Optional pure-C# offline MaxMind DB (.mmdb) at %LOCALAPPDATA%\Packetly\geoip.mmdb
///      (works even when online GeoIP is disabled; resolves both IPv4 and IPv6).
///   3. Opt-in online batch lookup via ip-api.com (HTTP, 100 public IPv4s per call)
///      with SOCKS5 fallback via PACKETLY_GEOIP_PROXY.
/// </summary>
internal sealed class GeoIpJob
{
    private const string Endpoint = "http://ip-api.com/batch?fields=status,countryCode,query";
    private readonly Db _db;
    private readonly HttpClient _http = new() { Timeout = TimeSpan.FromSeconds(15) };
    private readonly string _mmdbPath;
    private MmdbReader? _mmdb;
    private string? _mmdbError;
    private HttpClient? _proxyHttp;
    private string? _proxyKey;
    private long _failUntil;

    public static string DefaultMmdbPath => Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "Packetly",
        "geoip.mmdb");

    public GeoIpJob(Db db, string? mmdbPath = null)
    {
        _db = db;
        _mmdbPath = string.IsNullOrWhiteSpace(mmdbPath) ? DefaultMmdbPath : mmdbPath;
        ReloadMmdb(resetSentinel: false);
    }

    public bool OnlineEnabled => _db.GetMetaLong("geoip_enabled", 0) == 1;
    public bool Enabled => OnlineEnabled || MmdbLoaded;
    public string MmdbPath => _mmdbPath;
    public bool MmdbLoaded => Volatile.Read(ref _mmdb) != null;
    public string? MmdbError => _mmdbError;

    public (bool Loaded, string Path, string? DatabaseType, ulong BuildEpoch, string? Error) MmdbInfo()
    {
        var r = Volatile.Read(ref _mmdb);
        return r != null
            ? (true, _mmdbPath, r.DatabaseType, r.BuildEpoch, null)
            : (false, _mmdbPath, null, 0, _mmdbError);
    }

    public (bool Loaded, string Path, string? DatabaseType, ulong BuildEpoch, string? Error, int ResetCount) ReloadMmdb(bool resetSentinel = true)
    {
        MmdbReader? next = null;
        string? err = null;
        if (File.Exists(_mmdbPath))
        {
            try
            {
                next = MmdbReader.Open(_mmdbPath);
            }
            catch (Exception ex)
            {
                err = ex.Message;
            }
        }
        Interlocked.Exchange(ref _mmdb, next);
        _mmdbError = err;

        int resetCount = 0;
        if (next != null && resetSentinel)
            resetCount = _db.ResetSentinelRegions();

        return (next != null, _mmdbPath, next?.DatabaseType, next?.BuildEpoch ?? 0, err, resetCount);
    }

    /// <summary>Strictly parses host:port or socks5[h]://host:port proxy specs,
    /// rejecting whitespace or command flags.</summary>
    internal static bool TryParseProxy(string? raw, out string host, out int port)
    {
        host = "127.0.0.1";
        port = 10808;
        if (string.IsNullOrWhiteSpace(raw)) return true;

        var s = raw.Trim();
        if (s.IndexOfAny(new[] { ' ', '\t', '\r', '\n', '"', '\'' }) >= 0) return false;
        if (s.StartsWith("socks5h://", StringComparison.OrdinalIgnoreCase)) s = s[10..];
        else if (s.StartsWith("socks5://", StringComparison.OrdinalIgnoreCase)) s = s[9..];
        else if (s.Contains("://", StringComparison.Ordinal)) return false;

        s = s.TrimEnd('/');
        int colon = s.LastIndexOf(':');
        if (colon <= 0 || colon == s.Length - 1) return false;

        var h = s[..colon];
        if (h.StartsWith('[') && h.EndsWith(']') && h.Length > 2) h = h[1..^1];
        if (h.Length == 0 || h.StartsWith('-') || !int.TryParse(s[(colon + 1)..], out var p) || p is < 1 or > 65535)
            return false;

        host = h;
        port = p;
        return true;
    }

    public async Task RunCycleAsync(CancellationToken ct)
    {
        var mmdb = Volatile.Read(ref _mmdb);
        bool online = OnlineEnabled;
        if (mmdb == null && !online) return;

        var hosts = _db.HostsForGeoIp(mmdb != null ? 500 : 100);
        if (hosts.Count == 0) return;
        var now = DateTimeOffset.UtcNow.ToUnixTimeSeconds();

        var ips = new List<string>();
        foreach (var rawBytes in hosts)
        {
            if (rawBytes.Length is not (4 or 16))
            {
                _db.SetRegion(rawBytes, "--", now);
                continue;
            }
            var ipObj = new IPAddress(rawBytes);
            if (HostGrouping.IsLocalIp(ipObj))
            {
                _db.SetRegion(rawBytes, "LAN", now);
                continue;
            }
            if (mmdb != null)
            {
                var cc = mmdb.LookupCountry(ipObj);
                if (!string.IsNullOrEmpty(cc))
                {
                    _db.SetRegion(rawBytes, cc, now);
                    continue;
                }
                if (!online)
                {
                    _db.SetRegion(rawBytes, "--", now);
                    continue;
                }
            }
            if (rawBytes.Length == 16)
            {
                // ip-api's free batch endpoint is IPv4-only; mark sentinel so IPv6 never starves IPv4s
                _db.SetRegion(rawBytes, "--", now);
                continue;
            }
            if (online && ips.Count < 100)
                ips.Add(ipObj.ToString());
        }
        if (!online || ips.Count == 0 || now < _failUntil) return;

        string? body;
        try
        {
            body = await PostDirect(ips, ct).ConfigureAwait(false);
        }
        catch
        {
            body = await PostViaProxy(ips, ct).ConfigureAwait(false);
        }
        if (body == null)
        {
            _failUntil = now + 600; // both paths failed — back off 10 minutes
            return;
        }

        try
        {
            using var doc = JsonDocument.Parse(body);
            foreach (var item in doc.RootElement.EnumerateArray())
            {
                if (!item.TryGetProperty("query", out var q)) continue;
                var ipStr = q.GetString();
                if (ipStr == null || !IPAddress.TryParse(ipStr, out var ip)) continue;

                var status = item.TryGetProperty("status", out var st) ? st.GetString() : null;
                if (status != "success")
                {
                    _db.SetRegion(ip.GetAddressBytes(), "--", now);
                    continue;
                }
                if (!item.TryGetProperty("countryCode", out var cc)) continue;
                var code = cc.GetString();
                _db.SetRegion(ip.GetAddressBytes(), string.IsNullOrWhiteSpace(code) ? "--" : code.Trim().ToUpperInvariant(), now);
            }
        }
        catch { /* malformed body — try again next cycle */ }
    }

    private async Task<string?> PostDirect(List<string> ips, CancellationToken ct)
    {
        using var content = new StringContent(JsonSerializer.Serialize(ips), Encoding.UTF8, "application/json");
        using var resp = await _http.PostAsync(Endpoint, content, ct).ConfigureAwait(false);
        resp.EnsureSuccessStatusCode();
        return await resp.Content.ReadAsStringAsync(ct).ConfigureAwait(false);
    }

    private async Task<string?> PostViaProxy(List<string> ips, CancellationToken ct)
    {
        var rawProxy = Environment.GetEnvironmentVariable("PACKETLY_GEOIP_PROXY");
        if (!TryParseProxy(rawProxy, out var host, out var port)) return null;

        var key = $"{host}:{port}";
        if (_proxyHttp == null || _proxyKey != key)
        {
            _proxyHttp?.Dispose();
            var handler = new SocketsHttpHandler
            {
                Proxy = new WebProxy($"socks5://{host}:{port}"),
                UseProxy = true,
            };
            _proxyHttp = new HttpClient(handler) { Timeout = TimeSpan.FromSeconds(20) };
            _proxyKey = key;
        }

        try
        {
            using var content = new StringContent(JsonSerializer.Serialize(ips), Encoding.UTF8, "application/json");
            using var resp = await _proxyHttp.PostAsync(Endpoint, content, ct).ConfigureAwait(false);
            if (!resp.IsSuccessStatusCode) return null;
            var text = await resp.Content.ReadAsStringAsync(ct).ConfigureAwait(false);
            return text.TrimStart().StartsWith("[") ? text : null;
        }
        catch
        {
            return null;
        }
    }
}
