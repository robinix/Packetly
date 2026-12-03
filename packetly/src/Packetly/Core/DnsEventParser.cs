using System.Net;

namespace Packetly.Core;

/// <summary>
/// Parses passive ETW DNS-Client result strings and keeps a bounded in-memory IP -> domain cache.
/// </summary>
public static class DnsEventParser
{
    public static List<IPAddress> ParseResults(string? queryName, string? rawResults)
    {
        var list = new List<IPAddress>();
        if (string.IsNullOrWhiteSpace(queryName) || string.IsNullOrWhiteSpace(rawResults))
            return list;

        var seen = new HashSet<IPAddress>();
        var segments = rawResults.Split(';', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
        foreach (var seg in segments)
        {
            if (TryParseIpToken(seg, out var ip))
            {
                if (seen.Add(ip)) list.Add(ip);
                continue;
            }

            // ETW QueryResults may prefix records with "type: 5 alias" or space-separated fields.
            var parts = seg.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries);
            foreach (var part in parts)
            {
                if (TryParseIpToken(part.TrimEnd(','), out var subIp) && seen.Add(subIp))
                    list.Add(subIp);
            }
        }
        return list;
    }

    public static string? NormalizeDomain(string? queryName)
    {
        if (string.IsNullOrWhiteSpace(queryName)) return null;
        var clean = queryName.Trim().TrimEnd('.').ToLowerInvariant();
        if (clean.Length == 0 || clean.Length > 253) return null;
        return clean;
    }

    private static bool TryParseIpToken(string token, out IPAddress address)
    {
        address = IPAddress.None;
        if (string.IsNullOrEmpty(token)) return false;
        // Require '.' or ':' so bare record-type integers like "5" are not parsed as 0.0.0.5.
        if (!token.Contains('.') && !token.Contains(':')) return false;
        if (!IPAddress.TryParse(token, out var parsed)) return false;
        if (parsed.IsIPv4MappedToIPv6) parsed = parsed.MapToIPv4();
        if (IPAddress.IsLoopback(parsed) || parsed.Equals(IPAddress.Any) || parsed.Equals(IPAddress.IPv6Any))
            return false;
        address = parsed;
        return true;
    }
}

public sealed class PassiveDnsCache
{
    private const int DefaultMaxEntries = 8192;
    private const int MaxPendingEntries = 4096;
    private const long DefaultTtlSeconds = 86_400; // 24 hours

    private readonly object _lock = new();
    private readonly int _maxEntries;
    private readonly long _ttlSeconds;
    private readonly Dictionary<string, (string Domain, long SeenAt)> _entries = new(StringComparer.Ordinal);
    private readonly Dictionary<string, (byte[] Ip, string Domain, long SeenAt)> _pending = new(StringComparer.Ordinal);

    public PassiveDnsCache(int maxEntries = DefaultMaxEntries, long ttlSeconds = DefaultTtlSeconds)
    {
        _maxEntries = Math.Max(64, maxEntries);
        _ttlSeconds = Math.Max(60, ttlSeconds);
    }

    public int Count
    {
        get { lock (_lock) return _entries.Count; }
    }

    public void Record(string? queryName, string? rawResults, long nowUtc)
    {
        var domain = DnsEventParser.NormalizeDomain(queryName);
        if (domain is null) return;
        var ips = DnsEventParser.ParseResults(domain, rawResults);
        if (ips.Count == 0) return;

        lock (_lock)
        {
            foreach (var ip in ips)
            {
                var bytes = ip.GetAddressBytes();
                var key = Convert.ToHexString(bytes);

                if (!_entries.ContainsKey(key) && _entries.Count >= _maxEntries)
                    EvictStaleOrOldestLocked(nowUtc);

                _entries[key] = (domain, nowUtc);
                if (_pending.Count < MaxPendingEntries || _pending.ContainsKey(key))
                    _pending[key] = (bytes, domain, nowUtc);
            }
        }
    }

    public bool TryGetDomain(byte[] ipBytes, out string domain, long? nowUtc = null)
    {
        var key = Convert.ToHexString(ipBytes);
        var now = nowUtc ?? DateTimeOffset.UtcNow.ToUnixTimeSeconds();
        lock (_lock)
        {
            if (_entries.TryGetValue(key, out var entry))
            {
                if (now - entry.SeenAt <= _ttlSeconds)
                {
                    domain = entry.Domain;
                    return true;
                }
                _entries.Remove(key);
            }
        }
        domain = string.Empty;
        return false;
    }

    public List<(byte[] Ip, string Domain, long ResolvedAt)> DrainPending()
    {
        lock (_lock)
        {
            if (_pending.Count == 0) return [];
            var batch = new List<(byte[] Ip, string Domain, long ResolvedAt)>(_pending.Count);
            foreach (var kv in _pending)
                batch.Add(kv.Value);
            _pending.Clear();
            return batch;
        }
    }

    private void EvictStaleOrOldestLocked(long nowUtc)
    {
        List<string>? expired = null;
        string? oldestKey = null;
        long oldestTs = long.MaxValue;

        foreach (var kv in _entries)
        {
            if (nowUtc - kv.Value.SeenAt > _ttlSeconds)
            {
                expired ??= new List<string>();
                expired.Add(kv.Key);
            }
            else if (kv.Value.SeenAt < oldestTs)
            {
                oldestTs = kv.Value.SeenAt;
                oldestKey = kv.Key;
            }
        }

        if (expired is not null)
        {
            foreach (var k in expired) _entries.Remove(k);
        }

        if (_entries.Count >= _maxEntries && oldestKey is not null)
            _entries.Remove(oldestKey);
    }
}
