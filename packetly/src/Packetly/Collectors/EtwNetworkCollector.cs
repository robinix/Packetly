using System.Net;
using System.Runtime.InteropServices;
using Microsoft.Diagnostics.Tracing;
using Microsoft.Diagnostics.Tracing.Session;

namespace Packetly.Collectors;

/// <summary>
/// Real-time collector using a private named ETW session ("Packetly-ETW-Session")
/// so Packetly never interferes with the global NT Kernel Logger or other tools.
/// Enables Microsoft-Windows-Kernel-Network (mandatory) plus optional
/// Microsoft-Windows-Kernel-Process and Microsoft-Windows-DNS-Client providers.
/// </summary>
internal sealed class EtwNetworkCollector : IDisposable
{
    public const string SessionName = "Packetly-ETW-Session";

    internal static readonly Guid KernelNetworkGuid = new("7dd42a49-5329-4832-8dfd-43d979153a88");
    internal static readonly Guid KernelProcessGuid = new("22fb2cd6-0e7b-422b-a0c7-2fad1fd0e716");
    internal static readonly Guid DnsClientGuid = new("1c95126e-7eea-49a9-a3fe-a378b03ddb4d");
    private const ulong KernelProcessKeywordProcess = 0x10;

    private TraceEventSession? _session;
    private ETWTraceEventSource? _source;
    private Thread? _thread;
    private volatile bool _running;
    private volatile bool _processEnabled;
    private volatile bool _dnsEnabled;

    public bool Running => _running;
    public string? Error { get; private set; }
    public string ActiveDescription
    {
        get
        {
            var parts = new List<string>(3) { "net" };
            if (_processEnabled) parts.Add("proc");
            if (_dnsEnabled) parts.Add("dns");
            return $"etw (private: {string.Join('+', parts)})";
        }
    }

    public bool Start(
        Action<FlowEvent> onEvent,
        Action<int, string?>? onProcessStart = null,
        Action<int, long>? onProcessStop = null,
        Action<string, string, long>? onDnsResolved = null)
    {
        try
        {
            CleanupStaleOwnSession();
            _session = new TraceEventSession(SessionName)
            {
                StopOnDispose = true,
            };
            _session.EnableProvider(KernelNetworkGuid, TraceEventLevel.Informational, ulong.MaxValue);

            _processEnabled = false;
            if (onProcessStart != null || onProcessStop != null)
            {
                try
                {
                    _session.EnableProvider(KernelProcessGuid, TraceEventLevel.Informational, KernelProcessKeywordProcess);
                    _processEnabled = true;
                }
                catch
                {
                    _processEnabled = false;
                }
            }

            _dnsEnabled = false;
            if (onDnsResolved != null)
            {
                try
                {
                    _session.EnableProvider(DnsClientGuid, TraceEventLevel.Informational, ulong.MaxValue);
                    _dnsEnabled = true;
                }
                catch
                {
                    _dnsEnabled = false;
                }
            }
        }
        catch (Exception ex)
        {
            Error = ex.Message;
            _session?.Dispose();
            _session = null;
            return false;
        }

        _running = true;
        _thread = new Thread(() =>
        {
            try
            {
                using var source = new ETWTraceEventSource(SessionName, TraceEventSourceType.Session);
                _source = source;

                source.Dynamic.All += d =>
                {
                    var guid = d.ProviderGuid;
                    if (guid == KernelNetworkGuid)
                    {
                        switch ((int)d.ID)
                        {
                            case 10: Emit(onEvent, d, V4: true, isSend: true, proto: 6); break;
                            case 11: Emit(onEvent, d, V4: true, isSend: false, proto: 6); break;
                            case 42: Emit(onEvent, d, V4: true, isSend: true, proto: 17); break;
                            case 43: Emit(onEvent, d, V4: true, isSend: false, proto: 17); break;
                            case 26: Emit(onEvent, d, V4: false, isSend: true, proto: 6); break;
                            case 27: Emit(onEvent, d, V4: false, isSend: false, proto: 6); break;
                            case 58: Emit(onEvent, d, V4: false, isSend: true, proto: 17); break;
                            case 59: Emit(onEvent, d, V4: false, isSend: false, proto: 17); break;
                        }
                        return;
                    }

                    if (_processEnabled && guid == KernelProcessGuid)
                    {
                        try
                        {
                            var id = (int)d.ID;
                            if (id == 1 && onProcessStart != null)
                            {
                                var pid = ReadPayloadPid(d);
                                var image = d.PayloadByName("ImageName") as string;
                                if (pid > 0) onProcessStart(pid, image);
                            }
                            else if (id == 2 && onProcessStop != null)
                            {
                                var pid = ReadPayloadPid(d);
                                if (pid > 0) onProcessStop(pid, Unix(d.TimeStamp));
                            }
                        }
                        catch { }
                        return;
                    }

                    if (_dnsEnabled && guid == DnsClientGuid && onDnsResolved != null)
                    {
                        try
                        {
                            if ((int)d.ID is 3008 or 3018 or 3020)
                            {
                                var qname = d.PayloadByName("QueryName") as string;
                                var results = (d.PayloadByName("QueryResults") ?? d.PayloadByName("Results")) as string;
                                if (!string.IsNullOrWhiteSpace(qname) && !string.IsNullOrWhiteSpace(results))
                                    onDnsResolved(qname, results, Unix(d.TimeStamp));
                            }
                        }
                        catch { }
                    }
                };

                source.Process();
            }
            catch (Exception ex)
            {
                Error = "ETW stream ended: " + ex.Message;
            }
            finally
            {
                _source = null;
                _running = false;
            }
        })
        {
            IsBackground = true,
            Name = "packetly-etw",
        };
        _thread.Start();
        return true;
    }

    public void Stop()
    {
        try { _source?.StopProcessing(); } catch { }
        try { _session?.Stop(); } catch { /* session may already be gone */ }
        _thread?.Join(3000);
        _running = false;
        _session?.Dispose();
        _session = null;
    }

    public void Dispose() => Stop();

    private static void CleanupStaleOwnSession()
    {
        try
        {
            if (TraceEventSession.GetActiveSessionNames().Contains(SessionName, StringComparer.OrdinalIgnoreCase))
            {
                using var stale = new TraceEventSession(SessionName);
                stale.Stop();
            }
        }
        catch
        {
            // Ignore cleanup failure; Start() will surface any real creation error.
        }
    }

    private static int ReadPayloadPid(TraceEvent d)
    {
        try
        {
            var raw = d.PayloadByName("ProcessID");
            if (raw is int i && i > 0) return i;
            if (raw is uint u && u > 0 && u <= int.MaxValue) return (int)u;
        }
        catch { }
        if (d.EventDataLength >= 4)
        {
            int p = Marshal.ReadInt32(d.DataStart, 0);
            if (p > 0) return p;
        }
        return d.ProcessID;
    }

    private static void Emit(Action<FlowEvent> on, TraceEvent d, bool V4, bool isSend, int proto)
    {
        if (d.EventDataLength < (V4 ? 20 : 44)) return;

        int pid = Marshal.ReadInt32(d.DataStart, 0);
        long size = unchecked((uint)Marshal.ReadInt32(d.DataStart, 4));
        if (size <= 0) return;
        if (pid == 0) pid = d.ProcessID;

        IPAddress remote;
        int remotePort;
        if (V4)
        {
            var addr = new byte[4];
            Marshal.Copy(d.DataStart + (isSend ? 8 : 12), addr, 0, 4);
            remote = new IPAddress(addr);
            remotePort = NetPort(d.DataStart + (isSend ? 16 : 18)); // send: dport; recv: sport
        }
        else
        {
            var addr = new byte[16];
            Marshal.Copy(d.DataStart + (isSend ? 8 : 24), addr, 0, 16);
            remote = new IPAddress(addr);
            remotePort = NetPort(d.DataStart + (isSend ? 40 : 42));
        }

        on(isSend
            ? new FlowEvent(Unix(d.TimeStamp), pid, remote, remotePort, proto, 0, size)
            : new FlowEvent(Unix(d.TimeStamp), pid, remote, remotePort, proto, size, 0));
    }

    private static int NetPort(IntPtr p)
    {
        int v = Marshal.ReadInt16(p) & 0xFFFF;
        return ((v & 0xFF) << 8) | (v >> 8); // u16 in network byte order
    }

    // TraceEvent's TimeStamp carries local-time ticks with Kind=Unspecified.
    // Convert by explicit Kind: Utc ticks stay UTC, everything else is local.
    private static long Unix(DateTime ts) => ts.Kind switch
    {
        DateTimeKind.Utc => new DateTimeOffset(ts.Ticks, TimeSpan.Zero).ToUnixTimeSeconds(),
        _ => new DateTimeOffset(ts.Ticks, TimeZoneInfo.Local.GetUtcOffset(ts)).ToUnixTimeSeconds(),
    };
}
