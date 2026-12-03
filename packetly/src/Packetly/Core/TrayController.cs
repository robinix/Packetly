using System.Drawing;
using System.Windows.Forms;
using Packetly.Interop;

namespace Packetly.Core;

/// <summary>
/// Owns the notification-area icon on a dedicated STA thread with its own
/// WinForms message loop. Menu: open dashboard, pause/resume collection,
/// exit. Disposing stops the loop and removes the icon.
/// </summary>
internal sealed class TrayController : IDisposable
{
    private readonly Thread _thread;
    private readonly TaskCompletionSource<bool> _started = new();
    private readonly Action _openDashboard;
    private readonly Action _exit;
    private readonly Func<string> _togglePause;
    private volatile bool _disposeRequested;
    private volatile NotifyIcon? _notifyIcon;
    private volatile Control? _invoker;
    private long _lastOpenTick;
    private int _pauseBusy;

    public TrayController(Action openDashboard, Action exit, Func<string> togglePause)
    {
        _openDashboard = openDashboard;
        _exit = exit;
        _togglePause = togglePause;
        _thread = new Thread(Run) { IsBackground = true, Name = "packetly-tray" };
        _thread.SetApartmentState(ApartmentState.STA);
        _thread.Start();
        _started.Task.Wait(5000);
    }

    private void DebouncedOpen()
    {
        long now = Environment.TickCount64;
        long prev = Interlocked.Read(ref _lastOpenTick);
        if (now - prev < 500) return;
        if (Interlocked.CompareExchange(ref _lastOpenTick, now, prev) == prev)
            _openDashboard();
    }

    public void ShowNotification(string title, string text, ToolTipIcon iconKind = ToolTipIcon.Info)
    {
        if (_disposeRequested) return;
        var inv = _invoker;
        var ni = _notifyIcon;
        if (inv == null || ni == null || inv.IsDisposed || !inv.IsHandleCreated) return;
        try
        {
            inv.BeginInvoke(() =>
            {
                if (_disposeRequested) return;
                try { ni.ShowBalloonTip(4000, title, text, iconKind); } catch { }
            });
        }
        catch { }
    }

    private void Run()
    {
        try
        {
            using var invoker = new Control();
            _ = invoker.Handle;
            _invoker = invoker;

            using var appIcon = MakeIcon();
            using var icon = new NotifyIcon
            {
                Icon = appIcon,
                Text = "Packetly — network monitor",
                Visible = true,
            };
            _notifyIcon = icon;

            using var menu = new ContextMenuStrip();
            var pauseItem = new ToolStripMenuItem("Pause collection");
            pauseItem.Click += (_, _) =>
            {
                if (Interlocked.Exchange(ref _pauseBusy, 1) == 1) return;
                pauseItem.Enabled = false;
                _ = Task.Run(() =>
                {
                    string label = "Pause collection";
                    try { label = _togglePause(); }
                    catch { }
                    finally
                    {
                        Interlocked.Exchange(ref _pauseBusy, 0);
                        try
                        {
                            if (!menu.IsDisposed && menu.IsHandleCreated)
                            {
                                menu.BeginInvoke(() =>
                                {
                                    pauseItem.Text = label;
                                    pauseItem.Enabled = true;
                                });
                            }
                        }
                        catch { }
                    }
                });
            };
            menu.Items.Add("Open dashboard", null, (_, _) => DebouncedOpen());
            menu.Items.Add(pauseItem);
            menu.Items.Add(new ToolStripSeparator());
            menu.Items.Add("Exit", null, (_, _) => _exit());
            icon.ContextMenuStrip = menu;
            icon.MouseClick += (_, e) =>
            {
                if (e.Button == MouseButtons.Left) DebouncedOpen();
            };

            _started.TrySetResult(true);
            Application.Run(); // message loop for the notify icon

            if (_disposeRequested)
            {
                icon.Visible = false;
            }
        }
        catch
        {
            _started.TrySetResult(false);
        }
        finally
        {
            _notifyIcon = null;
            _invoker = null;
        }
    }

    private static Icon MakeIcon()
    {
        using var bmp = new Bitmap(64, 64);
        using (var g = Graphics.FromImage(bmp))
        {
            AppMark.Draw(g, 64);
        }
        IntPtr hIcon = bmp.GetHicon();
        try
        {
            using var tmp = Icon.FromHandle(hIcon);
            return (Icon)tmp.Clone();
        }
        finally
        {
            NativeMethods.DestroyIcon(hIcon);
        }
    }

    public void Dispose()
    {
        _disposeRequested = true;
        Application.Exit(); // ends the tray thread's message loop
        _thread.Join(2000);
    }
}
