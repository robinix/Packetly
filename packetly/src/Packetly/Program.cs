using System.Net;
using System.Net.Sockets;
using System.Security.AccessControl;
using System.Security.Cryptography;
using System.Security.Principal;
using System.Text;
using Packetly.Api;
using Packetly.Collectors;
using Packetly.Core;
using Packetly.Interop;
using Packetly.Storage;
using Microsoft.AspNetCore.Builder;
using Microsoft.AspNetCore.Connections;
using Microsoft.AspNetCore.Hosting;
using Microsoft.AspNetCore.Http;

// Packetly — collector + storage + REST API.
//   packetly                          long-running monitor with HTTP API + tray
//   packetly --smoke [--duration 60]  console smoke test
//   common: --db <path>  --mode auto|etw|poll  --port <1-65535>

int duration = 60;
string dbPath = "packetly.db";
bool explicitDb = false;
string mode = "auto";
int port = 8912;
bool smoke = args.Contains("--smoke");
for (int i = 0; i < args.Length; i++)
{
    switch (args[i])
    {
        case "--db":
            if (i + 1 >= args.Length) { Console.Error.WriteLine("--db requires a path"); return 2; }
            dbPath = args[++i];
            explicitDb = true;
            break;
        case "--duration":
            if (i + 1 >= args.Length || !int.TryParse(args[++i], out duration) || duration < 1)
            {
                Console.Error.WriteLine("--duration must be a positive integer");
                return 2;
            }
            break;
        case "--mode":
            if (i + 1 >= args.Length) { Console.Error.WriteLine("--mode requires auto|etw|poll"); return 2; }
            mode = args[++i];
            if (mode is not ("auto" or "etw" or "poll"))
            {
                Console.Error.WriteLine("--mode must be auto, etw, or poll");
                return 2;
            }
            break;
        case "--port":
            if (i + 1 >= args.Length || !int.TryParse(args[++i], out port) || port is < 1 or > 65535)
            {
                Console.Error.WriteLine("--port must be an integer between 1 and 65535");
                return 2;
            }
            break;
    }
}
bool elevated = new WindowsPrincipal(WindowsIdentity.GetCurrent()).IsInRole(WindowsBuiltInRole.Administrator);

if (args.Contains("--install-autostart")) return InstallAutostart(ResolveDbPath(dbPath, explicitDb));
if (args.Contains("--uninstall-autostart")) return UninstallAutostart();

dbPath = ResolveDbPath(dbPath, explicitDb);
if (smoke) return RunSmoke(dbPath, duration, mode, elevated);
return await RunServeAsync(dbPath, mode, port, elevated);

// ---- desktop integration ----

/// <summary>Explicit --db paths win; the default lives in LOCALAPPDATA and is
/// seeded once from the legacy dev location next to the project.</summary>
static string ResolveDbPath(string dbPath, bool explicitDb)
{
    if (explicitDb) return Path.GetFullPath(dbPath);
    var dir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Packetly");
    Directory.CreateDirectory(dir);
    var target = Path.Combine(dir, "packetly.db");

    // one-time migration from the pre-rename install (%LOCALAPPDATA%\GWLite)
    if (!File.Exists(target))
    {
        var oldDir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "GWLite");
        var oldDb = Path.Combine(oldDir, "gwlite.db");
        if (File.Exists(oldDb))
        {
            foreach (var (src, dst) in new[]
                     {
                         ("gwlite.db", "packetly.db"),
                         ("gwlite.db-wal", "packetly.db-wal"),
                         ("gwlite.db-shm", "packetly.db-shm"),
                         ("ui-prefs.txt", "ui-prefs.txt"),
                     })
            {
                var s = Path.Combine(oldDir, src);
                var d = Path.Combine(dir, dst);
                if (File.Exists(s) && !File.Exists(d))
                    File.Copy(s, d, false);
            }
            Console.WriteLine($"migrated data from {oldDir} to {dir}");
        }
    }

    if (!File.Exists(target))
    {
        var legacy = Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "packetly.db"));
        if (File.Exists(legacy))
        {
            foreach (var ext in new[] { "", "-wal", "-shm" })
                if (File.Exists(legacy + ext)) File.Copy(legacy + ext, target + ext, false);
            Console.WriteLine($"migrated database from {legacy} to {target}");
        }
    }
    return target;
}

static string? FindEdge()
{
    foreach (var baseDir in new[]
             {
                 Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86),
                 Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles),
                 Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
             })
    {
        var candidate = Path.Combine(baseDir, "Microsoft", "Edge", "Application", "msedge.exe");
        if (File.Exists(candidate)) return candidate;
    }
    return null;
}

static string WriteAppIcon()
{
    var dir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Packetly");
    Directory.CreateDirectory(dir);
    var path = Path.Combine(dir, "packetly.ico");
    using var bmp = new System.Drawing.Bitmap(64, 64);
    using (var g = System.Drawing.Graphics.FromImage(bmp))
    {
        AppMark.Draw(g, 64);
    }
    IntPtr hIcon = bmp.GetHicon();
    try
    {
        using var icon = System.Drawing.Icon.FromHandle(hIcon);
        using var fs = File.Create(path);
        icon.Save(fs);
    }
    finally
    {
        NativeMethods.DestroyIcon(hIcon);
    }
    return path;
}

static string NativeUiPath()
{
    var local = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Packetly", "packetly-ui.exe");
    if (File.Exists(local)) return local;
    var dev = Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "packetly-ui", "target", "release", "packetly-ui.exe"));
    return File.Exists(dev) ? dev : local;
}

/// <summary>Opens the dashboard: the native Rust window when available, then
/// an Edge app window, then the default browser.</summary>
static void OpenDashboard(int port)
{
    var url = $"http://127.0.0.1:{port}/";
    try
    {
        if (File.Exists(NativeUiPath()))
        {
            System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(NativeUiPath())
            {
                UseShellExecute = true,
            });
            return;
        }
        var edge = FindEdge();
        if (edge != null)
            System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(edge)
            {
                Arguments = $"--app={url}",
                UseShellExecute = true,
            });
        else
            System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(url) { UseShellExecute = true });
    }
    catch { }
}

/// <summary>Creates Start Menu + Desktop shortcuts that open the dashboard
/// in the native window. Runs ONLY from --install-autostart: recreating them
/// on every boot resurrected desktop icons the user had deliberately moved
/// or deleted.</summary>
static void CreateDashboardShortcuts()
{
    var iconPath = WriteAppIcon();
    // Shortcuts open the dashboard UI directly (GUI subsystem, no console).
    // The collector itself is the scheduled task's job; if the collector is
    // not running, launching packetly --serve would show a console window,
    // and schtasks /run fails non-elevated for a RunLevel-Highest task.
    static string PsEscape(string s) => s.Replace("'", "''");
    var ui = NativeUiPath();
    var uiDir = Path.GetDirectoryName(ui) ?? "";
    var script = "$ws = New-Object -ComObject WScript.Shell\n" +
        "$targets = @(\n" +
        "  (Join-Path ([Environment]::GetFolderPath('Desktop')) 'Packetly Dashboard.lnk'),\n" +
        "  (Join-Path $env:APPDATA 'Microsoft\\Windows\\Start Menu\\Programs\\Packetly Dashboard.lnk')\n" +
        ")\n" +
        "foreach ($t in $targets) {\n" +
        "  $lnk = $ws.CreateShortcut($t)\n" +
        "  $lnk.TargetPath = '" + PsEscape(ui) + "'\n" +
        "  $lnk.WorkingDirectory = '" + PsEscape(uiDir) + "'\n" +
        "  $lnk.IconLocation = '" + PsEscape(iconPath) + ",0'\n" +
        "  $lnk.Description = 'Packetly network monitor'\n" +
        "  $lnk.Save()\n" +
        "}\n" +
        "Write-Output 'shortcuts created'\n";
    try
    {
        RunPowerShell(script);
    }
    catch { }
}

// ---- shared pipeline startup ----

static int RunPowerShell(string script)
{
    var bytes = Encoding.Unicode.GetBytes(script);
    var psi = new System.Diagnostics.ProcessStartInfo
    {
        FileName = "powershell",
        Arguments = "-NoProfile -NonInteractive -EncodedCommand " + Convert.ToBase64String(bytes),
        RedirectStandardOutput = true,
        RedirectStandardError = true,
        UseShellExecute = false,
        CreateNoWindow = true,
    };
    using var p = System.Diagnostics.Process.Start(psi)!;
    var stderrTask = Task.Run(() => p.StandardError.ReadToEnd());
    var stdout = p.StandardOutput.ReadToEnd();
    var stderr = stderrTask.GetAwaiter().GetResult();
    p.WaitForExit();
    if (!string.IsNullOrWhiteSpace(stdout)) Console.WriteLine(stdout.Trim());
    if (!string.IsNullOrWhiteSpace(stderr)) Console.Error.WriteLine(stderr.Trim());
    return p.ExitCode;
}

static int InstallAutostart(string dbPath)
{
    var exe = Environment.ProcessPath
        ?? throw new InvalidOperationException("cannot resolve executable path");
    var dbAbs = Path.GetFullPath(dbPath);
    Console.WriteLine($"Registering scheduled task 'Packetly' (at logon, highest privileges): {exe} --serve --db {dbAbs}");
    var exeEsc = exe.Replace("'", "''");
    var dbEsc = dbAbs.Replace("'", "''").Replace("\"", "`\"");
    var script = $"""
        $ErrorActionPreference = 'Stop'
        $action = New-ScheduledTaskAction -Execute '{exeEsc}' -Argument '--serve --db "{dbEsc}"'
        $trigger = New-ScheduledTaskTrigger -AtLogOn
        $trigger.Delay = 'PT30S'
        $principal = New-ScheduledTaskPrincipal -UserId $env:USERNAME -RunLevel Highest
        Register-ScheduledTask -TaskName 'Packetly' -Action $action -Trigger $trigger -Principal $principal -Force | Out-Null
        Write-Output 'task registered'
        """;
    var rc = RunPowerShell(script);
    if (rc == 0)
    {
        Console.WriteLine("Packetly will start automatically at logon. Remove with: packetly --uninstall-autostart");
        // shortcuts are an install-time artifact: recreating them on every
        // boot resurrected desktop icons the user had moved/deleted
        CreateDashboardShortcuts();
    }
    else
    {
        Console.WriteLine("failed to register the scheduled task");
    }
    return rc;
}

static int UninstallAutostart()
{
    Console.WriteLine("Removing scheduled task 'Packetly'…");
    var rc = RunPowerShell("Unregister-ScheduledTask -TaskName 'Packetly' -Confirm:$false -ErrorAction Stop; Write-Output 'removed'");
    Console.WriteLine(rc == 0 ? "removed." : "failed to remove the task (was it installed?)");
    return rc;
}

// ---- shared pipeline startup ----

static (Db Db, TrafficRing Ring, ProcessTracker Tracker, AppRegistry Registry, TrafficWriter Writer,
         PassiveDnsCache DnsCache, EtwNetworkCollector? Etw, PollCollector? Poll, string UsedMode)
StartPipeline(string dbPath, string mode)
{
    var db = new Db(dbPath);
    try
    {
        var merged = db.ConsolidateUnidentifiedApps();
        if (merged.Count > 0) Log($"consolidated {merged.Count} legacy unidentified process rows by domain");
    }
    catch (Exception ex) { Log($"[consolidate] {ex.Message}"); }
    var tracker = new ProcessTracker();
    tracker.Refresh();
    var registry = new AppRegistry(db);
    var ring = new TrafficRing(300);
    var dnsCache = new PassiveDnsCache();
    var writer = new TrafficWriter(db, ring, tracker, registry, dnsCache);

    EtwNetworkCollector? etw = null;
    PollCollector? poll = null;
    string usedMode;
    if (mode is "auto" or "etw")
    {
        etw = new EtwNetworkCollector();
        if (etw.Start(writer.OnEvent, tracker.OnProcessStart, tracker.OnProcessStop, dnsCache.Record))
        {
            usedMode = etw.ActiveDescription;
        }
        else
        {
            Log($"ETW unavailable: {etw.Error}");
            etw.Dispose();
            etw = null;
            if (mode == "etw") throw new InvalidOperationException("ETW collector required but unavailable");
            poll = new PollCollector();
            poll.Start(writer.OnEvent);
            usedMode = "poll (no-admin fallback, TCP only)";
        }
    }
    else
    {
        poll = new PollCollector();
        poll.Start(writer.OnEvent);
        usedMode = "poll (forced)";
    }
    return (db, ring, tracker, registry, writer, dnsCache, etw, poll, usedMode);
}

static void StopPipeline(EtwNetworkCollector? etw, PollCollector? poll)
{
    etw?.Stop();
    poll?.Stop();
}

// ---- smoke mode (phase 1) ----

int RunSmoke(string dbPath, int duration, string mode, bool elevated)
{
    Console.WriteLine($"Packetly phase-1 smoke | db={Path.GetFullPath(dbPath)} | duration={duration}s");
    Console.WriteLine($"elevated: {elevated}");

    var (db, ring, tracker, registry, writer, _, etw, poll, usedMode) = StartPipeline(dbPath, mode);
    Console.WriteLine($"process tracker: {tracker.Count} processes resolved ({tracker.LastDiagnostic})");
    Console.WriteLine($"collector: {usedMode}");

    using var cts = new CancellationTokenSource(TimeSpan.FromSeconds(duration));
    var ct = cts.Token;
    Console.CancelKeyPress += (_, e) => { e.Cancel = true; cts.Cancel(); };

    var trackerTask = Task.Run(async () =>
    {
        while (!ct.IsCancellationRequested)
        {
            try { tracker.Refresh(); } catch { }
            try { await Task.Delay(2000, ct); } catch (OperationCanceledException) { break; }
        }
    });

    var writerTask = Task.Run(() =>
    {
        while (!ct.IsCancellationRequested)
        {
            try { writer.FlushOnce(); } catch (Exception ex) { Console.Error.WriteLine($"[writer] {ex.Message}"); }
            try { Task.Delay(1000, ct).Wait(ct); } catch (OperationCanceledException) { break; }
        }
        try { writer.FlushOnce(); } catch { }
    });

    var printTask = Task.Run(async () =>
    {
        while (!ct.IsCancellationRequested)
        {
            try { await Task.Delay(5000, ct); } catch (OperationCanceledException) { break; }
            var totals = new Dictionary<int, (long In, long Out)>();
            foreach (var b in ring.RecentSeconds(5))
                foreach (var (k, v) in b.Flows)
                {
                    var (i, o) = totals.TryGetValue(k.Pid, out var t) ? t : (0L, 0L);
                    totals[k.Pid] = (i + v.In, o + v.Out);
                }
            var stamp = DateTime.Now.ToString("HH:mm:ss");
            var top = totals.OrderByDescending(kv => kv.Value.In + kv.Value.Out).Take(5)
                .Select(kv =>
                {
                    var path = tracker.GetPath(kv.Key);
                    var name = path.Length > 0 ? Path.GetFileName(path) : $"unknown:pid{kv.Key}";
                    return $"{name} {Fmt(kv.Value.In + kv.Value.Out)} ({Fmt(kv.Value.In)}in/{Fmt(kv.Value.Out)}out)";
                });
            Console.WriteLine($"[{stamp}] seen={writer.EventsSeen} last5s: {(totals.Count == 0 ? "(no traffic)" : string.Join("  |  ", top))}");
        }
    });

    try { Task.Delay(TimeSpan.FromSeconds(duration), ct).Wait(ct); } catch (OperationCanceledException) { }

    Console.WriteLine("\nstopping...");
    StopPipeline(etw, poll);
    try { writerTask.Wait(3000); } catch { }

    var now = DateTimeOffset.UtcNow.ToUnixTimeSeconds();
    Console.WriteLine($"\ntotal events seen: {writer.EventsSeen}");
    Console.WriteLine($"tracker: {tracker.Count} processes known ({tracker.LastDiagnostic})");
    Console.WriteLine($"traffic_1s rows: {db.RowCount("traffic_1s")}");
    Console.WriteLine("\ntop apps this run (from SQLite):");
    foreach (var (name, inB, outB) in db.TopApps("traffic_1s", 0, now + 1, 15))
        Console.WriteLine($"  {name,-50} {Fmt(inB + outB),10}  ({Fmt(inB)} in / {Fmt(outB)} out)");
    db.Dispose();
    return 0;

    static string Fmt(long b) => b switch
    {
        >= 1L << 30 => $"{b / 1073741824.0:F2}GB",
        >= 1L << 20 => $"{b / 1048576.0:F2}MB",
        >= 1L << 10 => $"{b / 1024.0:F1}KB",
        _ => $"{b}B",
    };
}

// ---- serve mode (phase 2) ----

static bool IsPacketlyListening(int port)
{
    try
    {
        using var probe = new System.Net.Http.HttpClient { Timeout = TimeSpan.FromSeconds(2) };
        var status = probe.GetStringAsync($"http://127.0.0.1:{port}/api/status").GetAwaiter().GetResult();
        return status.Contains("\"app\":\"packetly\"", StringComparison.Ordinal)
            || status.Contains("\"app\": \"packetly\"", StringComparison.Ordinal);
    }
    catch
    {
        return false;
    }
}

static string LoadOrCreateApiToken()
{
    var dir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Packetly");
    Directory.CreateDirectory(dir);
    var path = Path.Combine(dir, "api-token");
    try
    {
        if (File.Exists(path))
        {
            var existing = File.ReadAllText(path, Encoding.UTF8).Trim();
            if (existing.Length >= 32) return existing;
        }
    }
    catch { }

    var token = Convert.ToHexString(RandomNumberGenerator.GetBytes(32)).ToLowerInvariant();
    File.WriteAllText(path, token, Encoding.ASCII);
    try
    {
        var fi = new FileInfo(path);
        var sec = fi.GetAccessControl();
        sec.SetAccessRuleProtection(isProtected: true, preserveInheritance: false);
        var sid = WindowsIdentity.GetCurrent().User;
        if (sid != null)
            sec.AddAccessRule(new FileSystemAccessRule(sid, FileSystemRights.FullControl, AccessControlType.Allow));
        sec.AddAccessRule(new FileSystemAccessRule(new SecurityIdentifier(WellKnownSidType.BuiltinAdministratorsSid, null), FileSystemRights.FullControl, AccessControlType.Allow));
        sec.AddAccessRule(new FileSystemAccessRule(new SecurityIdentifier(WellKnownSidType.LocalSystemSid, null), FileSystemRights.FullControl, AccessControlType.Allow));
        fi.SetAccessControl(sec);
    }
    catch { }
    return token;
}

static SocketException? FindSocketException(Exception ex)
{
    for (var cur = ex; cur != null; cur = cur.InnerException)
        if (cur is SocketException se) return se;
    return null;
}

async Task<int> RunServeAsync(string dbPath, string mode, int port, bool elevated)
{
    Log($"Packetly serve starting | db={Path.GetFullPath(dbPath)} | elevated={elevated}");

    // Acquire a per-port collector mutex BEFORE touching ETW so two launches
    // never fight over NT Kernel Logger or misdiagnose unrelated port conflicts.
    using var instanceMutex = new Mutex(true, $@"Local\PacketlyCollector_{port}", out bool createdNew);
    if (!createdNew)
    {
        if (IsPacketlyListening(port))
        {
            Log("another Packetly instance is already serving — opening its dashboard");
            OpenDashboard(port);
        }
        else
        {
            Log($"collector mutex for port {port} is already held, but API did not respond");
        }
        return 0;
    }

    if (IsPacketlyListening(port))
    {
        Log("another Packetly instance is already serving — opening its dashboard");
        OpenDashboard(port);
        return 0;
    }

    var apiToken = LoadOrCreateApiToken();
    var tokenBytes = Encoding.UTF8.GetBytes(apiToken);

    var (db, _, tracker, registry, writer, dnsCache, etw, poll, usedMode) = StartPipeline(dbPath, mode);
    Log($"collector: {usedMode}");
    var writeSync = new object();
    var collectorLock = new object();
    var aggregator = new Aggregator(db);
    var resolver = new HostResolver(db, () =>
    {
        lock (writeSync)
        {
            var removed = db.ConsolidateUnidentifiedApps();
            if (removed.Count > 0) registry.InvalidatePaths(removed);
        }
    });
    TrayController? trayRef = null;
    var alerts = new AlertEngine(db, (title, body) => trayRef?.ShowNotification(title, body));
    var geoip = new GeoIpJob(db);
    db.AppCreated += (id, path) =>
    {
        _ = Task.Run(() =>
        {
            try { alerts.OnAppCreated(id, path); } catch { /* alerting must never break collection */ }
            try { IconExtractor.TryExtract(db, (int)id, path); } catch { }
        });
    };
    Log($"process tracker: {tracker.Count} processes resolved ({tracker.LastDiagnostic})");

    var builder = WebApplication.CreateBuilder(new WebApplicationOptions
    {
        Args = args,
        ContentRootPath = AppContext.BaseDirectory,
    });
    builder.WebHost.UseUrls($"http://127.0.0.1:{port}");
    var app = builder.Build();
    var services = new AppServices(db, writer, tracker, usedMode, elevated, Path.GetFullPath(dbPath), alerts, geoip);

    // Loopback CSRF + bearer token guard on /api/* (allow unauthenticated /api/status)
    app.Use(async (ctx, next) =>
    {
        if (ctx.Request.Headers.TryGetValue("Origin", out var originVals))
        {
            var origin = originVals.ToString();
            if (!string.Equals(origin, $"http://127.0.0.1:{port}", StringComparison.OrdinalIgnoreCase)
                && !string.Equals(origin, $"http://localhost:{port}", StringComparison.OrdinalIgnoreCase))
            {
                ctx.Response.StatusCode = StatusCodes.Status403Forbidden;
                return;
            }
        }
        if (ctx.Request.Path.StartsWithSegments("/api")
            && !ctx.Request.Path.Equals("/api/status", StringComparison.OrdinalIgnoreCase))
        {
            var auth = ctx.Request.Headers.Authorization.ToString();
            var provided = auth.StartsWith("Bearer ", StringComparison.OrdinalIgnoreCase)
                ? auth["Bearer ".Length..].Trim()
                : "";
            var providedBytes = Encoding.UTF8.GetBytes(provided);
            if (providedBytes.Length != tokenBytes.Length
                || !CryptographicOperations.FixedTimeEquals(providedBytes, tokenBytes))
            {
                ctx.Response.StatusCode = StatusCodes.Status401Unauthorized;
                return;
            }
        }
        await next();
    });
    AppApi.MapApi(app, services);

    using var cts = new CancellationTokenSource();
    var ct = cts.Token;
    Console.CancelKeyPress += (_, e) => { e.Cancel = true; cts.Cancel(); app.Lifetime.StopApplication(); };
    app.Lifetime.ApplicationStopping.Register(() => cts.Cancel());

    var trackerLoop = Task.Run(async () =>
    {
        while (!ct.IsCancellationRequested)
        {
            try { tracker.Refresh(); } catch { }
            try { await Task.Delay(2000, ct); } catch (OperationCanceledException) { break; }
        }
    });

    long lastWriterErrorLog = 0;
    var writerLoop = Task.Run(async () =>
    {
        while (!ct.IsCancellationRequested)
        {
            try
            {
                lock (writeSync) writer.FlushOnce();
            }
            catch (Exception ex)
            {
                long nowErr = Environment.TickCount64;
                if (nowErr - lastWriterErrorLog > 10_000)
                {
                    lastWriterErrorLog = nowErr;
                    Log($"[writer] {ex.Message}");
                }
            }
            try { await Task.Delay(1000, ct); } catch (OperationCanceledException) { break; }
        }
        try { lock (writeSync) writer.FlushOnce(); } catch { }
    });

    var aggregatorLoop = Task.Run(async () =>
    {
        while (!ct.IsCancellationRequested)
        {
            try { aggregator.RunCycle(DateTimeOffset.UtcNow.ToUnixTimeSeconds()); } catch (Exception ex) { Log($"[aggregator] {ex.Message}"); }
            try { await Task.Delay(15000, ct); } catch (OperationCanceledException) { break; }
        }
    });

    var resolverLoop = Task.Run(async () =>
    {
        while (!ct.IsCancellationRequested)
        {
            try { await resolver.RunCycleAsync(ct); } catch (OperationCanceledException) { break; } catch { }
            try { await Task.Delay(30000, ct); } catch (OperationCanceledException) { break; }
        }
    });

    var dnsFlushLoop = Task.Run(async () =>
    {
        while (!ct.IsCancellationRequested)
        {
            try
            {
                var pending = dnsCache.DrainPending();
                if (pending.Count > 0)
                {
                    lock (writeSync)
                        db.UpsertHostnamesBatch(pending);
                }
            }
            catch (Exception ex) { Log($"[dns-flush] {ex.Message}"); }
            try { await Task.Delay(5000, ct); } catch (OperationCanceledException) { break; }
        }
    });

    var alertsLoop = Task.Run(async () =>
    {
        while (!ct.IsCancellationRequested)
        {
            try { alerts.RunCycle(DateTimeOffset.UtcNow.ToUnixTimeSeconds()); } catch (Exception ex) { Log($"[alerts] {ex.Message}"); }
            try { await Task.Delay(60000, ct); } catch (OperationCanceledException) { break; }
        }
    });

    // watchdog: restart collection after sleep/resume or ETW stream death
    bool paused = false;
    var watchdog = Task.Run(async () =>
    {
        while (!ct.IsCancellationRequested)
        {
            try
            {
                await Task.Delay(15000, ct);
                lock (collectorLock)
                {
                    if (paused) continue;
                    bool etwAlive = etw != null && etw.Running;
                    bool pollAlive = poll != null && poll.Running;
                    if (!etwAlive && !pollAlive)
                    {
                        Log("collector not running — restarting (watchdog)");
                        etw?.Dispose();
                        etw = null;
                        poll?.Dispose();
                        poll = null;

                        if (mode is "auto" or "etw")
                        {
                            etw = new EtwNetworkCollector();
                            if (etw.Start(writer.OnEvent, tracker.OnProcessStart, tracker.OnProcessStop, dnsCache.Record))
                            {
                                services.CollectorMode = etw.ActiveDescription;
                                Log("collector restarted (etw)");
                            }
                            else
                            {
                                Log($"ETW restart failed: {etw.Error}");
                                etw.Dispose();
                                etw = null;
                                if (mode == "etw")
                                {
                                    services.CollectorMode = "etw unavailable (retrying)";
                                }
                                else
                                {
                                    poll = new PollCollector();
                                    poll.Start(writer.OnEvent);
                                    services.CollectorMode = "poll (no-admin fallback, TCP only)";
                                    Log("collector restarted (poll)");
                                }
                            }
                        }
                        else
                        {
                            poll = new PollCollector();
                            poll.Start(writer.OnEvent);
                            services.CollectorMode = "poll (forced)";
                            Log("collector restarted (poll)");
                        }
                    }
                }
            }
            catch (OperationCanceledException) { break; }
            catch (Exception ex) { Log($"[watchdog] {ex.Message}"); }
        }
    });

    var geoipLoop = Task.Run(async () =>
    {
        while (!ct.IsCancellationRequested)
        {
            try { await geoip.RunCycleAsync(ct); } catch (OperationCanceledException) { break; } catch { }
            try { await Task.Delay(120000, ct); } catch (OperationCanceledException) { break; }
        }
    });

    _ = Task.Run(async () =>
    {
        // Fast startup backfill + one-time v3 icon upgrade (re-extracts icons with
        // MTA-safe PrivateExtractIconsW + DrawIconEx and fills name-only / moved exe siblings).
        try { await Task.Delay(1000, ct); } catch (OperationCanceledException) { return; }
        if (db.GetMetaLong("icon_v3_migrated", 0) == 0)
        {
            foreach (var (appId, path) in db.AllExeApps(600))
            {
                if (ct.IsCancellationRequested) return;
                try { IconExtractor.TryExtract(db, appId, path); } catch { }
            }
            db.SetMetaLong("icon_v3_migrated", 1);
        }
        while (!ct.IsCancellationRequested)
        {
            foreach (var (appId, path) in db.AppsWithoutIcon(300))
            {
                if (ct.IsCancellationRequested) return;
                try
                {
                    var png = IconExtractor.TryExtract(db, appId, path);
                    if (png == null)
                    {
                        var (sibIcon, sibPath) = db.FindSiblingAppIconOrPath(appId, path);
                        if (sibIcon != null) db.SetAppIcon(appId, sibIcon);
                        else if (sibPath != null) IconExtractor.TryExtract(db, appId, sibPath);
                    }
                }
                catch { }
            }
            try { await Task.Delay(300_000, ct); } catch (OperationCanceledException) { return; }
        }
    });

    string TogglePause()
    {
        lock (collectorLock)
        {
            if (!paused)
            {
                StopPipeline(etw, poll);
                etw?.Dispose();
                etw = null;
                poll?.Dispose();
                poll = null;
                paused = true;
                services.CollectorMode = "paused";
                return "Resume collection";
            }
            if (mode is "auto" or "etw")
            {
                etw = new EtwNetworkCollector();
                if (etw.Start(writer.OnEvent, tracker.OnProcessStart, tracker.OnProcessStop, dnsCache.Record))
                {
                    poll?.Dispose();
                    poll = null;
                    paused = false;
                    services.CollectorMode = etw.ActiveDescription;
                    return "Pause collection";
                }
                etw.Dispose();
                etw = null;
                if (mode == "etw")
                {
                    paused = false;
                    services.CollectorMode = "etw unavailable";
                    return "Pause collection";
                }
            }
            poll = new PollCollector();
            poll.Start(writer.OnEvent);
            paused = false;
            services.CollectorMode = mode == "poll" ? "poll (forced)" : "poll (no-admin fallback, TCP only)";
            return "Pause collection";
        }
    }

    using var tray = new TrayController(
        () => OpenDashboard(port),
        () => { cts.Cancel(); app.Lifetime.StopApplication(); },
        TogglePause);
    trayRef = tray;

    Log($"API listening on http://127.0.0.1:{port}/");

    // open the dashboard window shortly after startup - unless the user chose
    // "start minimized to tray" in settings (the tray icon opens it on click)
    if (StartMinimized())
    {
        Log("start minimized to tray is enabled - not opening the dashboard");
    }
    else
    {
        _ = Task.Run(async () =>
        {
            try
            {
                await Task.Delay(2500, ct);
                Log("opening dashboard window");
                OpenDashboard(port);
            }
            catch (OperationCanceledException) { }
        });
    }

    int exitCode = 0;
    try
    {
        await app.RunAsync();
    }
    catch (OperationCanceledException) { }
    catch (Exception ex) when (ex is AddressInUseException || FindSocketException(ex) is not null)
    {
        var se = FindSocketException(ex);
        if (IsPacketlyListening(port))
        {
            Log("another Packetly instance is already serving — opening its dashboard");
            OpenDashboard(port);
        }
        else if (se?.SocketErrorCode == SocketError.AccessDenied) // 10013 (often Hyper-V/WSL2 port exclusion)
        {
            Log($"ERROR: Port 127.0.0.1:{port} is blocked by Windows (SocketException 10013 — likely a Hyper-V/WSL2 dynamic port exclusion). Re-run scripts\\install.ps1 as Administrator or reserve port {port} with netsh.");
            exitCode = 1;
        }
        else
        {
            Log($"ERROR: Cannot bind 127.0.0.1:{port} ({se?.SocketErrorCode.ToString() ?? ex.GetType().Name}: {ex.Message}). Another application may be using port {port}.");
            exitCode = 1;
        }
    }

    Log("stopping...");
    cts.Cancel();
    lock (collectorLock)
    {
        StopPipeline(etw, poll);
        etw?.Dispose();
        etw = null;
        poll?.Dispose();
        poll = null;
    }
    await Task.WhenAll(Task.WhenAny(trackerLoop, Task.Delay(3000)), Task.WhenAny(writerLoop, Task.Delay(3000)),
                       Task.WhenAny(aggregatorLoop, Task.Delay(3000)), Task.WhenAny(resolverLoop, Task.Delay(3000)),
                       Task.WhenAny(dnsFlushLoop, Task.Delay(3000)),
                       Task.WhenAny(alertsLoop, Task.Delay(3000)), Task.WhenAny(geoipLoop, Task.Delay(3000)),
                       Task.WhenAny(watchdog, Task.Delay(3000)));
    try { aggregator.RunCycle(DateTimeOffset.UtcNow.ToUnixTimeSeconds()); } catch { }
    db.Dispose();
    Log("stopped.");
    return exitCode;
}

// ---- logging ----

static bool StartMinimized()
{
    try
    {
        var path = Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
            "Packetly", "ui-prefs.txt");
        if (!File.Exists(path)) return false;
        foreach (var line in File.ReadAllLines(path))
        {
            var idx = line.IndexOf('=');
            if (idx > 0 && line[..idx].Trim() == "startmin" && line[(idx + 1)..].Trim() == "1")
                return true;
        }
    }
    catch { }
    return false;
}

static string LogPath()
{
    var dir = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Packetly");
    Directory.CreateDirectory(dir);
    return Path.Combine(dir, "service.log");
}

static void Log(string msg)
{
    var line = $"[{DateTime.Now:yyyy-MM-dd HH:mm:ss}] {msg}";
    try
    {
        var path = LogPath();
        lock (LogGateHolder.Gate)
        {
            if (File.Exists(path) && new FileInfo(path).Length > 1_000_000)
                File.Move(path, path + ".old", true);
            File.AppendAllText(path, line + Environment.NewLine);
        }
    }
    catch { }
    Console.WriteLine(line);
}



static class LogGateHolder
{
    public static readonly object Gate = new();
}

