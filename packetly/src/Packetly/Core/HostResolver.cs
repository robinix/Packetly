using System.Net;
using Packetly.Storage;

namespace Packetly.Core;

/// <summary>
/// Best-effort reverse DNS for remote hosts. Claims hosts into the hosts
/// table as they appear, resolves missing hostnames with a small concurrency
/// cap and a per-IP retry cooldown; failures just leave the hostname null.
/// </summary>
internal sealed class HostResolver
{
    private readonly Db _db;
    private readonly Action? _onHostnamesResolved;
    private readonly SemaphoreSlim _slots = new(3);
    private readonly Dictionary<string, DateTimeOffset> _cooldowns = new();
    private static readonly TimeSpan Cooldown = TimeSpan.FromHours(1);
    private const int PerCycleLimit = 40;
    private int _resolvedInCycle;

    public HostResolver(Db db, Action? onHostnamesResolved = null)
    {
        _db = db;
        _onHostnamesResolved = onHostnamesResolved;
    }

    public async Task RunCycleAsync(CancellationToken ct)
    {
        var now = DateTimeOffset.UtcNow.ToUnixTimeSeconds();
        Interlocked.Exchange(ref _resolvedInCycle, 0);

        // discover hosts seen in recent traffic and claim them into the table
        var wm = _db.GetMetaLong("hosts_seen_wm", now - 600);
        var seen = _db.DistinctHosts(Math.Max(wm, now - 600));
        if (seen.Count > 0)
        {
            _db.ClaimHostsBatch(seen, now);
            _db.SetMetaLong("hosts_seen_wm", Math.Max(0, now - 2));
        }

        // evict expired cooldowns so long-running sessions stay bounded
        var nowDto = DateTimeOffset.UtcNow;
        lock (_cooldowns)
        {
            if (_cooldowns.Count > 256)
            {
                var expired = _cooldowns.Where(kv => kv.Value <= nowDto).Select(kv => kv.Key).ToList();
                foreach (var k in expired) _cooldowns.Remove(k);
            }
        }

        var pending = _db.HostsNeedingResolve(now, PerCycleLimit * 3);
        int started = 0;
        var tasks = new List<Task>();
        foreach (var ipBytes in pending)
        {
            if (started >= PerCycleLimit) break;
            var ip = ToIPAddress(ipBytes);
            if (ip == null) continue;
            var key = ip.ToString();
            lock (_cooldowns)
            {
                if (_cooldowns.TryGetValue(key, out var until) && nowDto < until) continue;
            }
            started++;
            tasks.Add(ResolveOne(ipBytes, ip, now, ct));
        }
        await Task.WhenAll(tasks).ConfigureAwait(false);
        if (Interlocked.CompareExchange(ref _resolvedInCycle, 0, 0) > 0)
        {
            try { _onHostnamesResolved?.Invoke(); } catch { }
        }
    }

    private async Task ResolveOne(byte[] ipBytes, IPAddress ip, long now, CancellationToken ct)
    {
        await _slots.WaitAsync(ct).ConfigureAwait(false);
        try
        {
            using var timeout = CancellationTokenSource.CreateLinkedTokenSource(ct);
            timeout.CancelAfter(TimeSpan.FromSeconds(3));
            string? name = null;
            try
            {
                var entry = await Dns.GetHostEntryAsync(ip.ToString(), timeout.Token).ConfigureAwait(false);
                var candidate = entry.HostName?.Trim();
                // Windows often echoes the IP literal when no PTR record exists
                if (!string.IsNullOrWhiteSpace(candidate) && !IPAddress.TryParse(candidate, out _))
                    name = candidate;
            }
            catch (OperationCanceledException) when (!ct.IsCancellationRequested) { /* resolution timed out */ }
            catch { /* NXDOMAIN / no PTR / socket errors — normal for most IPs */ }

            if (name != null)
            {
                _db.SetHostname(ipBytes, name, now);
                Interlocked.Increment(ref _resolvedInCycle);
            }
            else
            {
                lock (_cooldowns) _cooldowns[ip.ToString()] = DateTimeOffset.UtcNow.Add(Cooldown);
            }
        }
        finally
        {
            _slots.Release();
        }
    }

    private static IPAddress? ToIPAddress(byte[] bytes) => bytes.Length switch
    {
        4 => new IPAddress(bytes),
        16 => new IPAddress(bytes),
        _ => null,
    };
}
