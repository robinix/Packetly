<p align="center">
  <img src="assets/packetly.png" width="96" alt="Packetly logo">
</p>

<h1 align="center">Packetly</h1>

<p align="center">
  <strong>See exactly which app is using your internet — live, per second.</strong><br>
  A lightweight, open-source network monitor for Windows. No firewall, no scanner, no telemetry.
</p>

<p align="center">
  <a href="https://github.com/robinix/Packetly/releases/latest"><img src="https://img.shields.io/github/v/release/robinix/Packetly?label=latest%20release" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%2F%2011-blue" alt="Windows 10 / 11">
  <img src="https://img.shields.io/github/license/robinix/Packetly" alt="GPLv3 license">
</p>

<p align="center">
  <a href="https://github.com/robinix/Packetly/releases/latest"><strong>⬇ Download Packetly for Windows</strong></a>
</p>

![Packetly Traffic Monitor — live per-second download and upload, 24-hour view](assets/screenshot-traffic-monitor.png)

*Traffic Monitor: live download/upload, per-second, with a timeline you can drag to inspect any moment.*

## What it does

- **Live traffic, per app** — every byte attributed to the executable that caused it, from Windows ETW kernel-network events. Drag-select any region of the graph for a per-app and per-host breakdown.
- **Traffic tab** — top apps, remote hosts, traffic types (HTTPS / DNS / QUIC / …) and countries, in sortable columns. Click any app for its bandwidth, path, version, publisher, per-host breakdown and alerts.
- **Usage & quotas** — per-app or global usage over 5 minutes to 30 days or all time, with daily / weekly / monthly quotas and 75 / 90 / 100% alerts.
- **Alerts** — notifications when a new app appears on the network or a quota threshold is hit. Mute alerts per app; optional desktop tray notifications.
- **History that lasts** — 30-day view, exportable to CSV / JSON. Data is stored locally in SQLite with tiered 1 s / 60 s / hourly / daily rollups.

![Packetly Traffic tab — per-app, per-host, per-type and per-country breakdown](assets/screenshot-traffic.png)

*Traffic: which apps, hosts, traffic types and countries your bandwidth is going to.*

![Packetly Usage tab — per-app usage, distribution and quotas](assets/screenshot-usage.png)

*Usage: per-app totals over the day, with a distribution chart and quota controls.*

## Privacy

All data stays on your machine in `%LOCALAPPDATA%\Packetly\packetly.db`. **No telemetry.**

Hostnames come from reverse DNS. Country lookups (GeoIP) are **strictly opt-in and off by default**; when enabled, host IPs are batched to ip-api.com, or resolved fully offline from a local MaxMind database (`geoip.mmdb`). Private / LAN addresses are never sent anywhere. The local API is protected by a per-install token.

## Install

1. Download `Packetly-<version>-win-x64.zip` from the [Releases](https://github.com/robinix/Packetly/releases) page and extract it.
2. Run `scripts\install.ps1` (right-click → *Run with PowerShell*, or `powershell -ExecutionPolicy Bypass -File scripts\install.ps1`). It copies the apps to `%LOCALAPPDATA%\Packetly\`, registers the **Packetly** scheduled task (starts at logon, elevated — ETW needs admin), and starts it; the dashboard opens automatically.
3. Done. A tray icon appears; use it to pause collection or exit.

**Requirements:** Windows 10/11 x64, administrator approval for the one UAC prompt, and the [.NET 8 Desktop Runtime (x64)](https://dotnet.microsoft.com/download/dotnet/8.0).

To remove: `packetly.exe --uninstall-autostart`, delete `%LOCALAPPDATA%\Packetly\`, and delete the desktop / Start-Menu `Packetly Dashboard` shortcuts if you want.

Native Rust UI with Light, Dark AMOLED and Elite navy themes, 100–175% zoom, tray icon and per-app icons.

<details>
<summary>Build from source</summary>

```powershell
# collector (.NET 8 SDK)
dotnet build packetly/src/Packetly -c Release
# UI (Rust stable)
cargo build --release --manifest-path packetly-ui/Cargo.toml
```

Binaries land in `packetly/src/Packetly/bin/Release/net8.0-windows/packetly.exe` and `packetly-ui/target/release/packetly-ui.exe`. To run without installing: launch `packetly.exe` from an elevated prompt (serves the API on `127.0.0.1:8912` and opens the UI), then `packetly.exe --install-autostart` to register logon autostart.

</details>

<details>
<summary>Web dashboard (browser preview)</summary>

`web/` is a zero-dependency browser version of the dashboard. It renders the same chart pipeline as the Windows app (3-pass smoothing → Catmull-Rom → peak normalization → honest raw-peak y-scale), on **demo data** in hosted previews and on **live data** automatically when served from the collector itself (`http://127.0.0.1:8912`, same origin as the API).

```powershell
npm run dev        # or: bun run dev  — serves web/ on localhost:5173 (honors PORT)
```

It is fully additive: the desktop build and the release pipeline never touch this folder, so it is safe to iterate on (e.g. in Google AI Studio) and pull without affecting the Windows binaries.

</details>

<details>
<summary>How it works</summary>

- The **collector** (`packetly.exe`, .NET 8) opens a private ETW session (`Packetly-ETW-Session`) with the `NetworkTCPIP` keyword and parses kernel-network events (TCP/UDP, IPv4/IPv6) directly from their manifest layout, attributing every byte to a PID → executable. A polling fallback (live TCP owner tables) is used when ETW is unavailable.
- Events flow through a 1-second ring buffer into SQLite (WAL), where a 30 s aggregator rolls them up into 60 s / hourly / daily tiers with idempotent watermarked rollups and retention pruning.
- A small REST API on `127.0.0.1:8912` serves the data; the **UI** (`packetly-ui.exe`, Rust + egui/egui_plot) renders it. Both auto-start via the scheduled task and communicate over loopback only.
- GeoIP is off by default. When enabled it batches remote IPv4s to ip-api.com; if direct access is blocked it falls back to a local SOCKS5 proxy (default `127.0.0.1:10808`, override with the `PACKETLY_GEOIP_PROXY` environment variable).

</details>

<details>
<summary>Limitations & troubleshooting</summary>

- Transparent-proxy setups (WireSock/v2rayN relays) can attribute some relayed flows to `unknown:pidN` rows — bytes are never lost, but the originating app can't be identified without a WFP driver.
- ETW kernel sessions require elevation; the scheduled task runs at the highest integrity level for this reason.

**Collector crashes at logon with `0xE0434352` / API won't start (SocketException 10013 on port 8912).** On machines with Hyper-V / WSL2 / Docker Desktop, Windows reshuffles dynamic port-exclusion ranges at every boot and can swallow Packetly's loopback ports (8912 API, 8913 single-instance guard), making the bind fail. Check with `netsh interface ipv4 show excludedportrange protocol=tcp` and pin the ports permanently (elevated prompt):

```bat
net stop winnat
netsh int ipv4 add excludedportrange protocol=tcp startport=8912 numberofports=1 store=persistent
netsh int ipv4 add excludedportrange protocol=tcp startport=8913 numberofports=1 store=persistent
net start winnat
```

Then start Packetly again (`schtasks /run /tn Packetly` or just relaunch). The reservation survives reboots, so this is a one-time fix. The installer now reserves port 8912 for you.

</details>

## Releases & updates

Releases are built automatically by GitHub Actions when a `v*` tag is pushed (`.github/workflows/release.yml`): both binaries are compiled on a Windows runner, packaged into `Packetly-<tag>-win-x64.zip` and attached to the GitHub Release with auto-generated notes. To publish an update, bump the version and push a new tag.

## License

GPLv3 — see [LICENSE](LICENSE).
