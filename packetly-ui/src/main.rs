//! Packetly native UI — live network traffic monitor (egui + egui_plot).
//! v3.1: tabs, smooth filled graph with custom axis overlay, Traffic 4-column view,
//! Usage tab with quota form, Alerts tab, zoom 100-175 %, light/dark themes,
//! per-app icons, custom date range, single-instance guard.

// GUI subsystem: no console window in release builds (closing one killed the app).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use egui_plot::Plot;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

const API: &str = "http://127.0.0.1:8912";
const TOP_N: usize = 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ThemeKind {
    Obsidian,
    Elite,
    Dark,
    MidnightForest,
    SunsetSlate,
    Light,
}

impl ThemeKind {
    fn label(self) -> &'static str {
        match self {
            ThemeKind::Obsidian => "Obsidian (Charcoal)",
            ThemeKind::Elite => "Elite (Navy)",
            ThemeKind::Dark => "Dark (AMOLED)",
            ThemeKind::MidnightForest => "Midnight Forest",
            ThemeKind::SunsetSlate => "Sunset Slate",
            ThemeKind::Light => "Light",
        }
    }
    fn pref_str(self) -> &'static str {
        match self {
            ThemeKind::Obsidian => "obsidian",
            ThemeKind::Elite => "elite",
            ThemeKind::Dark => "dark",
            ThemeKind::MidnightForest => "forest",
            ThemeKind::SunsetSlate => "sunset",
            ThemeKind::Light => "light",
        }
    }
    fn from_pref(s: &str) -> Self {
        match s.trim() {
            "obsidian" => ThemeKind::Obsidian,
            "elite" => ThemeKind::Elite,
            "forest" => ThemeKind::MidnightForest,
            "sunset" => ThemeKind::SunsetSlate,
            "light" => ThemeKind::Light,
            _ => ThemeKind::Dark,
        }
    }
    fn all() -> [ThemeKind; 6] {
        [
            ThemeKind::Obsidian,
            ThemeKind::Elite,
            ThemeKind::Dark,
            ThemeKind::MidnightForest,
            ThemeKind::SunsetSlate,
            ThemeKind::Light,
        ]
    }
}

#[derive(Clone)]
struct Theme {
    nav_bg: egui::Color32,
    bg: egui::Color32,
    plot_bg: egui::Color32,
    card: egui::Color32,
    card2: egui::Color32,
    border: egui::Color32,
    text: egui::Color32,
    dim: egui::Color32,
    grid: egui::Color32,
    axis: egui::Color32,
    accent: egui::Color32,
    in_c: egui::Color32,
    out_c: egui::Color32,
    danger: egui::Color32,
}

impl Theme {
    fn for_kind(k: ThemeKind) -> Self {
        match k {
            ThemeKind::Obsidian => Self::obsidian(),
            ThemeKind::Elite => Self::elite(),
            ThemeKind::Dark => Self::dark(),
            ThemeKind::MidnightForest => Self::midnight_forest(),
            ThemeKind::SunsetSlate => Self::sunset_slate(),
            ThemeKind::Light => Self::light(),
        }
    }
    fn obsidian() -> Self {
        Self {
            nav_bg: egui::Color32::from_rgb(13, 15, 20),
            bg: egui::Color32::from_rgb(16, 18, 24),
            plot_bg: egui::Color32::from_rgb(16, 18, 24),
            card: egui::Color32::from_rgb(23, 26, 34),
            card2: egui::Color32::from_rgb(30, 34, 44),
            border: egui::Color32::from_rgb(42, 47, 60),
            text: egui::Color32::from_rgb(226, 232, 240),
            dim: egui::Color32::from_rgb(138, 148, 166),
            grid: srgb_alpha(egui::Color32::WHITE, 0.045),
            axis: egui::Color32::from_rgb(144, 154, 172),
            accent: egui::Color32::from_rgb(103, 232, 249),
            in_c: egui::Color32::from_rgb(139, 92, 246),
            out_c: egui::Color32::from_rgb(103, 232, 249),
            danger: egui::Color32::from_rgb(239, 96, 96),
        }
    }
    fn light() -> Self {
        Self {
            nav_bg: egui::Color32::WHITE,
            bg: egui::Color32::WHITE,
            plot_bg: egui::Color32::from_rgb(244, 247, 246),
            card: egui::Color32::WHITE,
            card2: egui::Color32::from_rgb(236, 242, 240),
            border: egui::Color32::from_rgb(218, 226, 224),
            text: egui::Color32::from_rgb(31, 41, 55),
            dim: egui::Color32::from_rgb(112, 124, 136),
            grid: srgb_alpha(egui::Color32::from_rgb(15, 23, 42), 0.07),
            axis: egui::Color32::from_rgb(100, 114, 126),
            accent: egui::Color32::from_rgb(13, 148, 136),
            in_c: egui::Color32::from_rgb(124, 58, 237),
            out_c: egui::Color32::from_rgb(13, 148, 136),
            danger: egui::Color32::from_rgb(220, 72, 68),
        }
    }
    fn dark() -> Self {
        Self {
            nav_bg: egui::Color32::from_rgb(8, 10, 12),
            bg: egui::Color32::from_rgb(6, 7, 9),
            plot_bg: egui::Color32::from_rgb(0, 0, 0),
            card: egui::Color32::from_rgb(14, 16, 20),
            card2: egui::Color32::from_rgb(21, 24, 30),
            border: egui::Color32::from_rgb(32, 37, 46),
            text: egui::Color32::from_rgb(226, 234, 242),
            dim: egui::Color32::from_rgb(130, 142, 156),
            grid: srgb_alpha(egui::Color32::WHITE, 0.055),
            axis: egui::Color32::from_rgb(134, 146, 160),
            accent: egui::Color32::from_rgb(34, 211, 238),
            in_c: egui::Color32::from_rgb(139, 92, 246),
            out_c: egui::Color32::from_rgb(34, 211, 238),
            danger: egui::Color32::from_rgb(239, 96, 96),
        }
    }
    fn elite() -> Self {
        Self {
            nav_bg: egui::Color32::from_rgb(12, 17, 30),
            bg: egui::Color32::from_rgb(15, 21, 36),
            plot_bg: egui::Color32::from_rgb(18, 26, 42),
            card: egui::Color32::from_rgb(25, 33, 52),
            card2: egui::Color32::from_rgb(30, 40, 62),
            border: egui::Color32::from_rgb(42, 53, 82),
            text: egui::Color32::from_rgb(208, 216, 232),
            dim: egui::Color32::from_rgb(122, 134, 162),
            grid: srgb_alpha(egui::Color32::WHITE, 0.04),
            axis: egui::Color32::from_rgb(136, 148, 174),
            accent: egui::Color32::from_rgb(132, 179, 60),
            in_c: egui::Color32::from_rgb(139, 92, 246),
            out_c: egui::Color32::from_rgb(45, 212, 191),
            danger: egui::Color32::from_rgb(230, 100, 90),
        }
    }
    fn midnight_forest() -> Self {
        Self {
            nav_bg: egui::Color32::from_rgb(9, 17, 15),
            bg: egui::Color32::from_rgb(11, 20, 18),
            plot_bg: egui::Color32::from_rgb(11, 21, 19),
            card: egui::Color32::from_rgb(17, 30, 27),
            card2: egui::Color32::from_rgb(23, 39, 35),
            border: egui::Color32::from_rgb(34, 56, 50),
            text: egui::Color32::from_rgb(218, 236, 230),
            dim: egui::Color32::from_rgb(124, 154, 144),
            grid: srgb_alpha(egui::Color32::WHITE, 0.045),
            axis: egui::Color32::from_rgb(132, 162, 152),
            accent: egui::Color32::from_rgb(52, 211, 153),
            in_c: egui::Color32::from_rgb(155, 114, 248),
            out_c: egui::Color32::from_rgb(52, 211, 153),
            danger: egui::Color32::from_rgb(239, 96, 96),
        }
    }
    fn sunset_slate() -> Self {
        Self {
            nav_bg: egui::Color32::from_rgb(17, 15, 22),
            bg: egui::Color32::from_rgb(21, 19, 27),
            plot_bg: egui::Color32::from_rgb(21, 19, 27),
            card: egui::Color32::from_rgb(30, 27, 39),
            card2: egui::Color32::from_rgb(38, 34, 50),
            border: egui::Color32::from_rgb(54, 48, 70),
            text: egui::Color32::from_rgb(232, 226, 240),
            dim: egui::Color32::from_rgb(148, 138, 166),
            grid: srgb_alpha(egui::Color32::WHITE, 0.045),
            axis: egui::Color32::from_rgb(154, 144, 174),
            accent: egui::Color32::from_rgb(251, 113, 133),
            in_c: egui::Color32::from_rgb(155, 114, 248),
            out_c: egui::Color32::from_rgb(251, 113, 133),
            danger: egui::Color32::from_rgb(248, 113, 113),
        }
    }
    fn alpha(c: egui::Color32, a: u8) -> egui::Color32 {
        egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
    }
}

/// Exact sRGB-space premultiplied alpha matching HTML5 Canvas `rgba(r,g,b,a)`.
/// Avoids egui's linear-to-sRGB gamma boost that washes out low-alpha fills & gridlines.
fn srgb_alpha(c: egui::Color32, a: f32) -> egui::Color32 {
    let a = a.clamp(0.0, 1.0);
    egui::Color32::from_rgba_premultiplied(
        (c.r() as f32 * a).round() as u8,
        (c.g() as f32 * a).round() as u8,
        (c.b() as f32 * a).round() as u8,
        (255.0 * a).round() as u8,
    )
}

/// Render a vertical linear-gradient area fill (matching web `createLinearGradient`)
/// using an egui triangle-strip mesh: `a_top` at `top_y` fading smoothly to `a_bot` at `base_y`.
fn paint_gradient_fill(
    painter: &egui::Painter,
    screen_pts: &[egui::Pos2],
    color: egui::Color32,
    top_y: f32,
    base_y: f32,
    a_top: f32,
    a_bot: f32,
) {
    if screen_pts.len() < 2 {
        return;
    }
    let span_y = (base_y - top_y).max(1.0);
    let bot_c = srgb_alpha(color, a_bot);
    let mut mesh = egui::Mesh::default();
    mesh.vertices.reserve(screen_pts.len() * 2);
    mesh.indices.reserve((screen_pts.len() - 1) * 6);
    for (i, pt) in screen_pts.iter().enumerate() {
        let y = pt.y.min(base_y);
        let frac = ((y - top_y) / span_y).clamp(0.0, 1.0);
        let a = a_top + (a_bot - a_top) * frac;
        let top_c = srgb_alpha(color, a);
        let vi = (i * 2) as u32;
        mesh.colored_vertex(egui::Pos2::new(pt.x, y), top_c);
        mesh.colored_vertex(egui::Pos2::new(pt.x, base_y), bot_c);
        if i > 0 {
            let prev = vi - 2;
            mesh.add_triangle(prev, prev + 1, vi);
            mesh.add_triangle(prev + 1, vi + 1, vi);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Render a stacked vertical-gradient band strictly between `lower_pts` and `upper_pts`
/// so Upload sits cleanly on top of Download without muddying overlapping fills.
fn paint_stacked_band_fill(
    painter: &egui::Painter,
    lower_pts: &[egui::Pos2],
    upper_pts: &[egui::Pos2],
    color: egui::Color32,
    a_top: f32,
    a_bot: f32,
) {
    let n = lower_pts.len().min(upper_pts.len());
    if n < 2 {
        return;
    }
    let top_c = srgb_alpha(color, a_top);
    let bot_c = srgb_alpha(color, a_bot);
    let mut mesh = egui::Mesh::default();
    mesh.vertices.reserve(n * 2);
    mesh.indices.reserve((n - 1) * 6);
    for i in 0..n {
        let up = upper_pts[i];
        let lo = lower_pts[i];
        let y_top = up.y.min(lo.y);
        let y_bot = lo.y;
        let vi = (i * 2) as u32;
        mesh.colored_vertex(egui::Pos2::new(up.x, y_top), top_c);
        mesh.colored_vertex(egui::Pos2::new(lo.x, y_bot), bot_c);
        if i > 0 {
            let prev = vi - 2;
            mesh.add_triangle(prev, prev + 1, vi);
            mesh.add_triangle(prev + 1, vi + 1, vi);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

const PALETTE: [egui::Color32; 10] = [
    egui::Color32::from_rgb(240, 130, 165),
    egui::Color32::from_rgb(242, 207, 60),
    egui::Color32::from_rgb(240, 139, 44),
    egui::Color32::from_rgb(79, 195, 161),
    egui::Color32::from_rgb(91, 155, 213),
    egui::Color32::from_rgb(167, 139, 218),
    egui::Color32::from_rgb(230, 106, 92),
    egui::Color32::from_rgb(124, 195, 92),
    egui::Color32::from_rgb(96, 165, 250),
    egui::Color32::from_rgb(200, 160, 120),
];

fn series_color(idx: usize) -> egui::Color32 {
    PALETTE[idx % PALETTE.len()]
}

#[derive(Clone, Copy, PartialEq)]
enum Range {
    M5,
    H3,
    H24,
    D7,
    D30,
    Unlimited,
}

impl Range {
    fn all() -> [Range; 6] {
        [
            Range::M5,
            Range::H3,
            Range::H24,
            Range::D7,
            Range::D30,
            Range::Unlimited,
        ]
    }
    fn key(self) -> &'static str {
        match self {
            Range::M5 => "5m",
            Range::H3 => "3h",
            Range::H24 => "24h",
            Range::D7 => "7d",
            Range::D30 => "30d",
            Range::Unlimited => "unlimited",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Range::M5 => "5 Minutes",
            Range::H3 => "3 Hours",
            Range::H24 => "24 Hours",
            Range::D7 => "7 Days",
            Range::D30 => "30 Days",
            Range::Unlimited => "All Time",
        }
    }
    fn refresh(self) -> Duration {
        match self {
            Range::M5 => Duration::from_millis(750),
            Range::H3 => Duration::from_millis(5000),
            _ => Duration::from_millis(60000),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Graph,
    Traffic,
    Usage,
    Alerts,
}

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Tab::Graph => "Traffic Monitor",
            Tab::Traffic => "Traffic",
            Tab::Usage => "Usage",
            Tab::Alerts => "Alerts",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum UsagePeriod {
    Today,
    Week,
    Month,
    M5,
    H3,
    H24,
    D7,
    D30,
    All,
    Custom,
}

impl UsagePeriod {
    fn key(self) -> &'static str {
        match self {
            UsagePeriod::Today => "today",
            UsagePeriod::Week => "week",
            UsagePeriod::Month => "month",
            _ => "today",
        }
    }
    /// span of the window in seconds; None for calendar periods
    fn span(self) -> Option<i64> {
        match self {
            UsagePeriod::M5 => Some(300),
            UsagePeriod::H3 => Some(3 * 3600),
            UsagePeriod::H24 => Some(86400),
            UsagePeriod::D7 => Some(7 * 86400),
            UsagePeriod::D30 => Some(30 * 86400),
            UsagePeriod::All => Some(0),
            _ => None,
        }
    }
    fn label(self) -> &'static str {
        match self {
            UsagePeriod::Today => "Today",
            UsagePeriod::Week => "This week",
            UsagePeriod::Month => "This month",
            UsagePeriod::M5 => "5 Minutes",
            UsagePeriod::H3 => "3 Hours",
            UsagePeriod::H24 => "24 Hours",
            UsagePeriod::D7 => "7 Days",
            UsagePeriod::D30 => "30 Days",
            UsagePeriod::All => "All Time",
            UsagePeriod::Custom => "Custom range",
        }
    }
    fn all() -> [UsagePeriod; 10] {
        [
            UsagePeriod::Today,
            UsagePeriod::Week,
            UsagePeriod::Month,
            UsagePeriod::M5,
            UsagePeriod::H3,
            UsagePeriod::H24,
            UsagePeriod::D7,
            UsagePeriod::D30,
            UsagePeriod::All,
            UsagePeriod::Custom,
        ]
    }
}

#[derive(Clone, PartialEq)]
enum RangeSel {
    Preset(Range),
    Custom(i64, i64),
}

impl RangeSel {
    fn query(&self) -> String {
        match self {
            RangeSel::Preset(r) => format!("range={}", r.key()),
            RangeSel::Custom(f, t) => format!("range=custom&from={}&to={}", f, t),
        }
    }
    fn label(&self) -> String {
        match self {
            RangeSel::Preset(r) => r.label().to_string(),
            RangeSel::Custom(f, t) => {
                let (_, m0, d0, hh0, mm0, _) = civil(*f);
                let (_, m1, d1, hh1, mm1, _) = civil(*t);
                if m0 == m1 && d0 == d1 {
                    format!("Custom {:02}:{:02}-{:02}:{:02}", hh0, mm0, hh1, mm1)
                } else {
                    format!("Custom {:02}/{:02}-{:02}/{:02}", d0, m0, d1, m1)
                }
            }
        }
    }
    fn refresh(&self) -> Duration {
        match self {
            RangeSel::Preset(r) => r.refresh(),
            RangeSel::Custom(f, t) => {
                if t - f <= 3 * 3600 {
                    Duration::from_millis(5000)
                } else {
                    Duration::from_millis(60000)
                }
            }
        }
    }
    fn x_step(&self, span: f64) -> f64 {
        match self {
            RangeSel::Preset(r) => match r {
                // GlassWire-matching label intervals:
                // 5m->20s, 3h->10m, 24h->1h, 7d->12h, 30d->2d, all->8d
                Range::M5 => 20.0,
                Range::H3 => 600.0,
                Range::H24 => 3600.0,
                Range::D7 => 43200.0,
                Range::D30 => 172800.0,
                Range::Unlimited => 691200.0,
            },
            RangeSel::Custom(_, _) => {
                // ~15 labels like the reference
                let raw = span / 15.0;
                for s in [
                    10.0, 20.0, 30.0, 60.0, 120.0, 300.0, 600.0, 1200.0, 1800.0,
                    3600.0, 7200.0, 14400.0, 21600.0, 43200.0, 86400.0, 172800.0,
                    691200.0,
                ] {
                    if raw <= s {
                        return s;
                    }
                }
                nice_step(raw)
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum AxisMode {
    Time,
    Hm,
    DayTime,
    Date,
}

fn axis_mode_for(sel: &RangeSel, span: f64) -> AxisMode {
    match sel {
        RangeSel::Preset(r) => match r {
            Range::M5 => AxisMode::Time,
            Range::H3 | Range::H24 => AxisMode::Hm,
            Range::D7 => AxisMode::DayTime,
            Range::D30 | Range::Unlimited => AxisMode::Date,
        },
        RangeSel::Custom(_, _) => {
            let step = sel.x_step(span);
            if step < 60.0 {
                AxisMode::Time
            } else if step < 3600.0 {
                AxisMode::Hm
            } else if step < 86400.0 {
                AxisMode::DayTime
            } else {
                AxisMode::Date
            }
        }
    }
}

#[derive(Clone)]
struct Series {
    name: String,
    color: egui::Color32,
    points: Vec<[f64; 2]>,
}

#[derive(Clone, Default)]
struct TrafficData {
    from: f64,
    to: f64,
    tier: String,
    rows: Vec<(f64, i64, f64, f64)>,
    names: HashMap<i64, String>,
}

#[derive(Clone, Default)]
struct GroupData {
    from: f64,
    to: f64,
    rows: Vec<(f64, i64, f64, f64)>,
    names: HashMap<i64, String>,
}


#[derive(Clone, Copy, Default)]
struct LanWan {
    lan_in: f64,
    lan_out: f64,
    wan_in: f64,
    wan_out: f64,
    live_in_bps: f64,
    live_out_bps: f64,
}

#[derive(Clone)]
struct AppRow {
    id: i64,
    name: String,
    icon: Option<Vec<u8>>,
    in_bytes: f64,
    out_bytes: f64,
}

#[derive(Clone)]
struct HostRow {
    label: String,
    region: Option<String>,
    in_bytes: f64,
    out_bytes: f64,
}

#[derive(Clone)]
struct QuotaRow {
    app_id: Option<i64>,
    app_name: String,
    period: String,
    limit: f64,
    used: f64,
    ratio: f64,
}

#[derive(Clone)]
struct EventRow {
    id: i64,
    ts: f64,
    kind: i64,
    app_id: Option<i64>,
    app_name: Option<String>,
    data: String,
}

#[derive(Clone, Copy, PartialEq)]
enum AlertFilter {
    All,
    Important,
    Logs,
    FirstActivity,
    AppInfo,
    Quota,
}

impl AlertFilter {
    fn label(self) -> &'static str {
        match self {
            AlertFilter::All => "All Alerts",
            AlertFilter::Important => "Important",
            AlertFilter::Logs => "Logs",
            AlertFilter::FirstActivity => "First network activity",
            AlertFilter::AppInfo => "Application info monitor",
            AlertFilter::Quota => "Quota monitor",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum AlertRange {
    AllTime,
    Day,
    Week,
    Month,
}

impl AlertRange {
    fn label(self) -> &'static str {
        match self {
            AlertRange::AllTime => "All Time",
            AlertRange::Day => "Day",
            AlertRange::Week => "Week",
            AlertRange::Month => "Month",
        }
    }
    fn seconds(self) -> Option<f64> {
        match self {
            AlertRange::AllTime => None,
            AlertRange::Day => Some(86_400.0),
            AlertRange::Week => Some(7.0 * 86_400.0),
            AlertRange::Month => Some(30.0 * 86_400.0),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum SortKey {
    Total,
    Down,
    Up,
    Name,
    Hosts,
}

impl SortKey {
    fn label(self) -> &'static str {
        match self {
            SortKey::Total => "Total",
            SortKey::Down => "Download",
            SortKey::Up => "Upload",
            SortKey::Name => "Name",
            SortKey::Hosts => "Hosts",
        }
    }
    fn short_label(self) -> &'static str {
        match self {
            SortKey::Total => "Total",
            SortKey::Down => "Down",
            SortKey::Up => "Up",
            SortKey::Name => "Name",
            SortKey::Hosts => "Hosts",
        }
    }
    fn all() -> [SortKey; 4] {
        [SortKey::Total, SortKey::Down, SortKey::Up, SortKey::Name]
    }

    fn sel_keys() -> [SortKey; 4] {
        [
            SortKey::Total,
            SortKey::Down,
            SortKey::Up,
            SortKey::Hosts,
        ]
    }

    fn host_keys() -> [SortKey; 4] {
        [SortKey::Total, SortKey::Down, SortKey::Up, SortKey::Name]
    }
}

#[derive(Clone, Debug, PartialEq)]
enum RowIcon {
    App(i64),
    Flag(String),
    Lan,
    Globe,
    None,
}

impl RowIcon {
    fn sort_key(&self) -> (u8, i64, &str) {
        match self {
            RowIcon::App(id) => (0, *id, ""),
            RowIcon::Flag(c) => (1, 0, c.as_str()),
            RowIcon::Lan => (2, 0, ""),
            RowIcon::Globe => (3, 0, ""),
            RowIcon::None => (4, 0, ""),
        }
    }
}

#[derive(Clone)]
struct TrafficRow {
    label: String,
    sub: Option<String>,
    icon: RowIcon,
    in_bytes: f64,
    out_bytes: f64,
}

#[derive(Clone)]
struct UsageAppRow {
    id: i64,
    name: String,
    in_bytes: f64,
    out_bytes: f64,
    total_bytes: f64,
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Paint a texture centered inside `slot` while preserving its natural aspect ratio.
fn paint_icon_fit(painter: &egui::Painter, tex: &egui::TextureHandle, slot: egui::Rect) {
    let sz = tex.size_vec2();
    let dest = if sz.x > 0.0 && sz.y > 0.0 {
        let scale = (slot.width() / sz.x).min(slot.height() / sz.y);
        egui::Rect::from_center_size(slot.center(), egui::vec2(sz.x * scale, sz.y * scale))
    } else {
        slot
    };
    painter.image(
        tex.id(),
        dest,
        egui::Rect::from_min_max(egui::Pos2::new(0.0, 0.0), egui::Pos2::new(1.0, 1.0)),
        egui::Color32::WHITE,
    );
}

fn tie_break_traffic(a: &TrafficRow, b: &TrafficRow) -> std::cmp::Ordering {
    a.label
        .to_lowercase()
        .cmp(&b.label.to_lowercase())
        .then_with(|| a.label.cmp(&b.label))
        .then_with(|| a.sub.cmp(&b.sub))
        .then_with(|| a.icon.sort_key().cmp(&b.icon.sort_key()))
}

fn sort_traffic_rows(rows: &mut [TrafficRow], key: SortKey) {
    match key {
        SortKey::Total | SortKey::Hosts => rows.sort_by(|a, b| {
            (b.in_bytes + b.out_bytes)
                .partial_cmp(&(a.in_bytes + a.out_bytes))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| tie_break_traffic(a, b))
        }),
        SortKey::Down => rows.sort_by(|a, b| {
            b.in_bytes
                .partial_cmp(&a.in_bytes)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| tie_break_traffic(a, b))
        }),
        SortKey::Up => rows.sort_by(|a, b| {
            b.out_bytes
                .partial_cmp(&a.out_bytes)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| tie_break_traffic(a, b))
        }),
        SortKey::Name => rows.sort_by(tie_break_traffic),
    }
}

#[derive(Clone, Default)]
struct SelApp {
    app_id: i64,
    name: String,
    host_count: i64,
    in_bytes: f64,
    out_bytes: f64,
}

#[derive(Clone, Default)]
struct AppHostRow {
    label: String,
    region: Option<String>,
    in_bytes: f64,
    out_bytes: f64,
}

#[derive(Clone, Default)]
struct AppDetail {
    app_id: i64,
    name: String,
    path: Option<String>,
    publisher: Option<String>,
    version: Option<String>,
    in_bytes: f64,
    out_bytes: f64,
    alert_count: i64,
    hosts: Vec<AppHostRow>,
    alerts: Vec<EventRow>,
    range: (i64, i64),
}

#[derive(Clone, Default)]
struct UiFlags {
    startup_state: Option<bool>,
    startup_pending: bool,
    startup_loading: bool,
    geoip_state: Option<bool>,
    geoip_loading: bool,
    notifications_state: Option<bool>,
    mmdb_loaded: bool,
    mmdb_type: Option<String>,
    mmdb_err: Option<String>,
    mmdb_pending: bool,
    storage_db_bytes: Option<u64>,
    storage_wal_bytes: Option<u64>,
    compact_pending: bool,
    compact_note: Option<String>,
    quota_err: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum ScrubDrag {
    None,
    Left,
    Right,
    Pan {
        anchor_frac: f64,
        orig_lo: f64,
        orig_hi: f64,
    },
}

impl Default for ScrubDrag {
    fn default() -> Self {
        Self::None
    }
}

fn apply_scrub_drag(lo: f64, hi: f64, drag: ScrubDrag, frac: f64) -> (f64, f64) {
    const MIN_SPAN: f64 = 0.02;
    let frac = frac.clamp(0.0, 1.0);
    match drag {
        ScrubDrag::None => (lo, hi),
        ScrubDrag::Left => (frac.min((hi - MIN_SPAN).max(0.0)), hi),
        ScrubDrag::Right => (lo, frac.max((lo + MIN_SPAN).min(1.0))),
        ScrubDrag::Pan {
            anchor_frac,
            orig_lo,
            orig_hi,
        } => {
            let span = (orig_hi - orig_lo).clamp(MIN_SPAN, 1.0);
            let mut nlo = orig_lo + (frac - anchor_frac);
            if nlo < 0.0 {
                nlo = 0.0;
            }
            if nlo + span > 1.0 {
                nlo = (1.0 - span).max(0.0);
            }
            (nlo, (nlo + span).min(1.0))
        }
    }
}

fn project_mini_x(ts: f64, x0: f64, x1: f64, left: f32, width: f32) -> f32 {
    let span = (x1 - x0).max(1e-6);
    left + (((ts - x0) / span) as f32) * width
}

#[derive(Clone, Copy, Debug)]
struct LiveViewport {
    x0: f64,
    x1: f64,
    live_ceil: f64,
    vis_span: f64,
}

fn compute_live_viewport(
    p_x0: f64,
    p_x1: f64,
    bucket: f64,
    is_live_5m: bool,
    wall_now: f64,
) -> LiveViewport {
    let span_full = (p_x1 - p_x0).max(bucket);
    let (live_delay, live_ceil, vis_span) = if is_live_5m && span_full > 20.0 {
        (
            7.0,
            (p_x1 - 2.0).max(p_x0 + bucket),
            (span_full - 15.0).clamp(1.0, 285.0),
        )
    } else {
        (0.0, p_x1, span_full)
    };
    let min_x1 = (p_x0 + bucket).min(live_ceil);
    let x1 = (wall_now - live_delay).clamp(min_x1, live_ceil);
    let x0 = (x1 - vis_span).max(p_x0);
    LiveViewport {
        x0,
        x1,
        live_ceil,
        vis_span,
    }
}

#[derive(Clone, Copy, Debug)]
struct ArcLabelLayout {
    font_size: f32,
    max_text_w: f32,
    bell_offset_y: f32,
    total_offset_y: f32,
}

fn compute_arc_label_layout(arc_r: f32, stroke_w: f32, label: &str) -> ArcLabelLayout {
    let inner_r = (arc_r - stroke_w * 0.5).max(8.0_f32);
    let max_text_w = (2.0_f32 * inner_r - 8.0_f32).max(16.0_f32);
    let chars = label.chars().count().max(1) as f32;
    let fit_size = (max_text_w / (chars * 0.56_f32)) * 0.95_f32;
    let font_size = fit_size.clamp(8.5_f32, 12.0_f32);
    ArcLabelLayout {
        font_size,
        max_text_w,
        bell_offset_y: -(arc_r * 0.50_f32),
        total_offset_y: -1.5_f32,
    }
}

fn compute_sel_popup_pos(
    frame: egui::Rect,
    sel_x0: f32,
    sel_x1: f32,
    popup_w: f32,
    popup_h: f32,
    y_axis_gutter: f32,
) -> egui::Pos2 {
    let lo_x = sel_x0.min(sel_x1);
    let hi_x = sel_x0.max(sel_x1);
    let pad = 8.0_f32;
    let gap = 12.0_f32;
    let min_x = frame.left() + y_axis_gutter;
    let max_x = (frame.right() - popup_w - pad).max(min_x);

    let right_x = hi_x + gap;
    let left_x = lo_x - gap - popup_w;
    let raw_x = if right_x <= max_x {
        right_x
    } else if left_x >= min_x {
        left_x
    } else {
        0.5_f32 * (lo_x + hi_x) - 0.5_f32 * popup_w
    };
    let x = raw_x.clamp(min_x, max_x);

    let min_y = frame.top() + pad;
    let max_y = (frame.bottom() - popup_h - pad).max(min_y);
    let y = (frame.bottom() - popup_h - 14.0_f32).clamp(min_y, max_y);
    egui::Pos2::new(x, y)
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn export_traffic_csv(range: &str, apps: &[AppRow], hosts: &[HostRow]) -> String {
    let mut out = String::from("kind,name,region,in_bytes,out_bytes,total_bytes\n");
    for a in apps {
        out.push_str(&format!(
            "app,{},,{:.0},{:.0},{:.0}\n",
            csv_escape(&a.name),
            a.in_bytes,
            a.out_bytes,
            a.in_bytes + a.out_bytes
        ));
    }
    for h in hosts {
        out.push_str(&format!(
            "host,{},{},{:.0},{:.0},{:.0}\n",
            csv_escape(&h.label),
            csv_escape(h.region.as_deref().unwrap_or("")),
            h.in_bytes,
            h.out_bytes,
            h.in_bytes + h.out_bytes
        ));
    }
    let _ = range;
    out
}

fn export_traffic_json(range: &str, apps: &[AppRow], hosts: &[HostRow]) -> String {
    let apps_v: Vec<serde_json::Value> = apps
        .iter()
        .map(|a| {
            serde_json::json!({
                "id": a.id,
                "name": a.name,
                "inBytes": a.in_bytes as i64,
                "outBytes": a.out_bytes as i64,
                "totalBytes": (a.in_bytes + a.out_bytes) as i64,
            })
        })
        .collect();
    let hosts_v: Vec<serde_json::Value> = hosts
        .iter()
        .map(|h| {
            serde_json::json!({
                "host": h.label,
                "region": h.region,
                "inBytes": h.in_bytes as i64,
                "outBytes": h.out_bytes as i64,
                "totalBytes": (h.in_bytes + h.out_bytes) as i64,
            })
        })
        .collect();
    serde_json::to_string_pretty(&serde_json::json!({
        "range": range,
        "apps": apps_v,
        "hosts": hosts_v,
    }))
    .unwrap_or_else(|_| "{}".to_string())
}

fn export_usage_csv(_period: &str, rows: &[UsageAppRow]) -> String {
    let mut out = String::from("app_id,app_name,in_bytes,out_bytes,total_bytes\n");
    for r in rows {
        out.push_str(&format!(
            "{},{},{:.0},{:.0},{:.0}\n",
            r.id,
            csv_escape(&r.name),
            r.in_bytes,
            r.out_bytes,
            r.total_bytes
        ));
    }
    out
}

fn export_usage_json(period: &str, rows: &[UsageAppRow], total: f64) -> String {
    let apps_v: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| {
            serde_json::json!({
                "appId": r.id,
                "name": r.name,
                "inBytes": r.in_bytes as i64,
                "outBytes": r.out_bytes as i64,
                "totalBytes": r.total_bytes as i64,
            })
        })
        .collect();
    serde_json::to_string_pretty(&serde_json::json!({
        "period": period,
        "totalBytes": total as i64,
        "apps": apps_v,
    }))
    .unwrap_or_else(|_| "{}".to_string())
}

fn write_export_to_downloads(prefix: &str, ext: &str, contents: &str) -> Result<String, String> {
    let dir = std::env::var("USERPROFILE")
        .map(|u| std::path::PathBuf::from(u).join("Downloads"))
        .unwrap_or_else(|_| std::env::temp_dir());
    let _ = std::fs::create_dir_all(&dir);
    let ts = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let filename = format!("packetly-{}-{}.{}", prefix, ts, ext);
    let path = dir.join(&filename);
    std::fs::write(&path, contents).map_err(|e| e.to_string())?;
    Ok(filename)
}

#[derive(Clone, Default)]
struct SelData {
    apps: Vec<SelApp>,
    t0: f64,
    t1: f64,
    total_in: f64,
    total_out: f64,
    lanwan: LanWan,
    hosts: Vec<HostRow>,
}

#[derive(Clone, Default)]
struct Snapshot {
    traffic: Option<TrafficData>,
    apps: Vec<AppRow>,
    all_apps: Vec<(i64, String)>,
    hosts: Vec<HostRow>,
    type_data: Option<GroupData>,
    country_data: Option<GroupData>,
    icons: HashMap<i64, Vec<u8>>,
    lanwan: LanWan,
    usage_per_app: Vec<UsageAppRow>,
    usage_total: f64,
    usage_in: f64,
    usage_out: f64,
    quotas: Vec<QuotaRow>,
    events: Vec<EventRow>,
    muted_apps: HashSet<i64>,
    events_seen_id: i64,
    unseen: i64,
    collector: String,
    status_ok: bool,
    error: Option<String>,
    sel: Option<SelData>,
    scrub_lanwan: Option<LanWan>,
    app_detail: Option<AppDetail>,
    usage_range: (i64, i64),
    app_version: String,
}

struct Rendered {
    ver: u64,
    r: usize,
    target_k: f64,
    series: Arc<Vec<Vec<[f64; 2]>>>,
}

struct ChartCache {
    version: u64,
    theme: ThemeKind,
    pivot: Option<Arc<Pivot>>,
    rendered: Option<Rendered>,
    mini: Option<(u64, ThemeKind, Arc<Vec<Vec<[f64; 2]>>>)>,
}

#[derive(Clone, Default)]
struct Pivot {
    x0: f64,
    x1: f64,
    y_max: f64,
    bucket: f64,
    n: usize,
    series: Vec<Series>,
}

fn fmt_b(b: f64) -> String {
    let (d, s) = if b.abs() >= 1.0e9 {
        (b / 1.0e9, "GB")
    } else if b.abs() >= 1.0e6 {
        (b / 1.0e6, "MB")
    } else if b.abs() >= 1.0e3 {
        (b / 1.0e3, "KB")
    } else {
        (b, "B")
    };
    if s == "B" {
        format!("{} B", b as i64)
    } else {
        format!("{:.2} {}", d, s)
    }
}

#[allow(dead_code)]
fn bucket_unit(bucket: f64) -> String {
    if bucket <= 1.5 {
        "/s".to_string()
    } else if bucket < 59.5 {
        format!("/{}s", bucket.round() as i64)
    } else if bucket <= 60.5 {
        "/m".to_string()
    } else if bucket < 3599.5 {
        format!("/{}m", (bucket / 60.0).round() as i64)
    } else if bucket <= 3600.5 {
        "/h".to_string()
    } else if bucket < 86399.5 {
        format!("/{}h", (bucket / 3600.0).round() as i64)
    } else if bucket <= 86400.5 {
        "/d".to_string()
    } else {
        format!("/{}d", (bucket / 86400.0).round() as i64)
    }
}

fn clean_app_display(name: &str) -> String {
    let s = name.trim();
    if let Some(rest) = s.strip_prefix("unidentified:") {
        if rest.is_empty() || rest == "general" {
            return "Background Traffic".to_string();
        }
        if rest == "local-network" {
            return "Local Network (System)".to_string();
        }
        return format!("{} (System)", rest);
    }
    if let Some(rest) = s.strip_prefix("name:") {
        let trimmed = rest.trim();
        return if trimmed.is_empty() {
            "System Process".to_string()
        } else {
            trimmed.to_string()
        };
    }
    if s.starts_with("unknown:") {
        return "Background Traffic".to_string();
    }
    s.to_string()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum GraphMode {
    Speed,
    Data,
}

impl GraphMode {
    fn label(self) -> &'static str {
        match self {
            GraphMode::Speed => "Speed",
            GraphMode::Data => "Data",
        }
    }
    fn pref_str(self) -> &'static str {
        match self {
            GraphMode::Speed => "speed",
            GraphMode::Data => "data",
        }
    }
    fn from_pref(s: &str) -> Self {
        match s.trim() {
            "data" => GraphMode::Data,
            _ => GraphMode::Speed,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SpeedUnit {
    BytesPerSec,
    BitsPerSec,
}

impl SpeedUnit {
    fn all() -> [SpeedUnit; 2] {
        [SpeedUnit::BytesPerSec, SpeedUnit::BitsPerSec]
    }
    fn label(self) -> &'static str {
        match self {
            SpeedUnit::BytesPerSec => "Bytes/s (KB/s, MB/s)",
            SpeedUnit::BitsPerSec => "Bits/s (Kbps, Mbps)",
        }
    }
    fn pref_str(self) -> &'static str {
        match self {
            SpeedUnit::BytesPerSec => "bytes",
            SpeedUnit::BitsPerSec => "bits",
        }
    }
    fn from_pref(s: &str) -> Self {
        match s.trim() {
            "bits" => SpeedUnit::BitsPerSec,
            _ => SpeedUnit::BytesPerSec,
        }
    }
    fn factor(self) -> f64 {
        match self {
            SpeedUnit::BytesPerSec => 1.0,
            SpeedUnit::BitsPerSec => 8.0,
        }
    }
}

fn fmt_speed(bytes_per_sec: f64, unit: SpeedUnit) -> String {
    let v = bytes_per_sec.max(0.0) * unit.factor();
    match unit {
        SpeedUnit::BytesPerSec => format!("{}/s", fmt_b(v)),
        SpeedUnit::BitsPerSec => {
            if v >= 1.0e9 {
                format!("{:.2} Gbps", v / 1.0e9)
            } else if v >= 1.0e6 {
                format!("{:.2} Mbps", v / 1.0e6)
            } else if v >= 1.0e3 {
                format!("{:.2} Kbps", v / 1.0e3)
            } else {
                format!("{} bps", v.round() as i64)
            }
        }
    }
}

fn fmt_rate_unit(bytes: f64, seconds: f64, unit: SpeedUnit) -> String {
    if seconds <= 0.0 {
        return fmt_speed(0.0, unit);
    }
    fmt_speed(bytes / seconds, unit)
}

fn fmt_axis_num(v: f64) -> String {
    let s = format!("{:.2}", v);
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if trimmed == "-0" || trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

fn fmt_speed_compact(bytes_per_sec: f64, unit: SpeedUnit) -> String {
    let v = bytes_per_sec.max(0.0) * unit.factor();
    let (divisor, suffix) = match unit {
        SpeedUnit::BytesPerSec => {
            if v >= 1.0e9 {
                (1.0e9, "GB/s")
            } else if v >= 1.0e6 {
                (1.0e6, "MB/s")
            } else if v >= 1.0e3 {
                (1.0e3, "KB/s")
            } else {
                (1.0, "B/s")
            }
        }
        SpeedUnit::BitsPerSec => {
            if v >= 1.0e9 {
                (1.0e9, "Gbps")
            } else if v >= 1.0e6 {
                (1.0e6, "Mbps")
            } else if v >= 1.0e3 {
                (1.0e3, "Kbps")
            } else {
                (1.0, "bps")
            }
        }
    };
    format!("{} {}", fmt_axis_num(v / divisor), suffix)
}

fn fmt_volume_compact(bytes: f64) -> String {
    let v = bytes.max(0.0);
    let (divisor, suffix) = if v >= 1.0e12 {
        (1.0e12, "TB")
    } else if v >= 1.0e9 {
        (1.0e9, "GB")
    } else if v >= 1.0e6 {
        (1.0e6, "MB")
    } else if v >= 1.0e3 {
        (1.0e3, "KB")
    } else {
        (1.0, "B")
    };
    format!("{} {}", fmt_axis_num(v / divisor), suffix)
}

fn compute_y_axis_top(y_max_bps: f64, unit: SpeedUnit, target_ticks: usize) -> f64 {
    let factor = unit.factor();
    let target_disp = (y_max_bps * 1.25 * factor).max(1000.0 * factor);
    let step_disp = nice_step(target_disp / target_ticks.max(2) as f64);
    let top_disp = (target_disp / step_disp).ceil() * step_disp;
    top_disp / factor
}

/// Generate clean single-unit Y-axis ticks (`(bytes_per_sec, label)`) locked to one
/// unit determined by `y_top_bps` so ticks never jump mid-axis (e.g. KB/s -> MB/s).
fn compute_y_axis_ticks(
    y_top_bps: f64,
    unit: SpeedUnit,
    target_ticks: usize,
) -> Vec<(f64, String)> {
    let factor = unit.factor();
    let top_disp = (y_top_bps * factor).max(100.0);
    let step_disp = nice_step(top_disp / target_ticks.max(2) as f64);
    let (divisor, suffix) = match unit {
        SpeedUnit::BytesPerSec => {
            if top_disp >= 1.0e9 {
                (1.0e9, "GB/s")
            } else if top_disp >= 1.0e6 {
                (1.0e6, "MB/s")
            } else if top_disp >= 1.0e3 {
                (1.0e3, "KB/s")
            } else {
                (1.0, "B/s")
            }
        }
        SpeedUnit::BitsPerSec => {
            if top_disp >= 1.0e9 {
                (1.0e9, "Gbps")
            } else if top_disp >= 1.0e6 {
                (1.0e6, "Mbps")
            } else if top_disp >= 1.0e3 {
                (1.0e3, "Kbps")
            } else {
                (1.0, "bps")
            }
        }
    };
    let mut ticks = Vec::new();
    let mut dv = step_disp;
    while dv <= top_disp * 1.02 && ticks.len() < 16 {
        let lbl = format!("{} {}", fmt_axis_num(dv / divisor), suffix);
        ticks.push((dv / factor, lbl));
        dv += step_disp;
    }
    ticks
}

fn compute_y_axis_volume_top(y_max_bytes: f64, target_ticks: usize) -> f64 {
    let target = (y_max_bytes * 1.10).max(1000.0);
    let step = nice_step(target / target_ticks.max(2) as f64);
    (target / step).ceil() * step
}

/// Generate clean single-unit cumulative volume ticks (`(bytes, label)`), e.g.
/// `["50 MB", "100 MB", "150 MB", "200 MB"]` without trailing `.00` noise.
fn compute_y_axis_volume_ticks(y_top_bytes: f64, target_ticks: usize) -> Vec<(f64, String)> {
    let top = y_top_bytes.max(100.0);
    let step = nice_step(top / target_ticks.max(2) as f64);
    let (divisor, suffix) = if top >= 1.0e12 {
        (1.0e12, "TB")
    } else if top >= 1.0e9 {
        (1.0e9, "GB")
    } else if top >= 1.0e6 {
        (1.0e6, "MB")
    } else if top >= 1.0e3 {
        (1.0e3, "KB")
    } else {
        (1.0, "B")
    };
    let mut ticks = Vec::new();
    let mut v = step;
    while v <= top * 1.02 && ticks.len() < 16 {
        ticks.push((v, format!("{} {}", fmt_axis_num(v / divisor), suffix)));
        v += step;
    }
    ticks
}

/// Prevent top Y-axis labels from colliding with the top plot border:
/// when a gridline sits within 18 px of `rect_top`, tuck the label cleanly below it.
fn y_label_pos(py: f32, rect_top: f32) -> (f32, egui::Align2) {
    if py < rect_top + 18.0_f32 {
        (py + 3.0_f32, egui::Align2::LEFT_TOP)
    } else {
        (py - 4.0_f32, egui::Align2::LEFT_BOTTOM)
    }
}

fn hash_hue(s: &str) -> f32 {
    let mut h: u32 = 2166136261;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    ((h.wrapping_mul(137508) >> 8) % 360) as f32 / 10.0
}

fn color_for(key: &str) -> egui::Color32 {
    let (r, g, b) = hsv_to_rgb(hash_hue(key), 0.62, 0.62);
    egui::Color32::from_rgb(r, g, b)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r1, g1, b1) = match h as i32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (
        ((r1 + m) * 255.0) as u8,
        ((g1 + m) * 255.0) as u8,
        ((b1 + m) * 255.0) as u8,
    )
}

fn country_flag(code: &str) -> String {
    if code.len() == 2 {
        code.to_uppercase()
            .chars()
            .map(|c| char::from_u32(0x1F1E6 + c as u32 - 65).unwrap_or(' '))
            .collect()
    } else {
        String::new()
    }
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 3 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    // convert to the machine's local zone — the old pure-UTC math showed times
    // offset by the local UTC offset (e.g. +03:30).
    use chrono::{Datelike, TimeZone, Timelike};
    let dt = chrono::Local
        .timestamp_opt(secs, 0)
        .single()
        .unwrap_or_else(|| chrono::Local.timestamp_opt(0, 0).single().unwrap_or_default());
    (
        dt.year() as i64,
        dt.month(),
        dt.day(),
        dt.hour(),
        dt.minute(),
        dt.second(),
    )
}

fn ymd_secs(y: i32, m: u32, d: u32, hh: u32, mi: u32, ss: u32) -> Option<i64> {
    use chrono::TimeZone;
    chrono::Local
        .with_ymd_and_hms(y, m, d, hh, mi, ss)
        .single()
        .map(|dt| dt.timestamp())
}

/// Returns inclusive local unix-second bounds [00:00:00, 23:59:59] for `(y, m, d)`,
/// handling 23h/25h DST transition days accurately.
fn local_day_bounds(y: i32, m: u32, d: u32) -> (i64, i64) {
    use chrono::TimeZone;
    let date = chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap_or_default();
    let start_naive = date.and_hms_opt(0, 0, 0).unwrap_or_default();
    let start = match chrono::Local.from_local_datetime(&start_naive) {
        chrono::LocalResult::Single(dt) => dt.timestamp(),
        chrono::LocalResult::Ambiguous(dt, _) => dt.timestamp(),
        chrono::LocalResult::None => ymd_secs(y, m, d, 0, 0, 0).unwrap_or(0),
    };
    let next_date = date.succ_opt().unwrap_or(date);
    let next_naive = next_date.and_hms_opt(0, 0, 0).unwrap_or_default();
    let next_start = match chrono::Local.from_local_datetime(&next_naive) {
        chrono::LocalResult::Single(dt) => dt.timestamp(),
        chrono::LocalResult::Ambiguous(dt, _) => dt.timestamp(),
        chrono::LocalResult::None => start + 86400,
    };
    (start, (next_start - 1).max(start))
}

fn local_date_of(secs: i64) -> chrono::NaiveDate {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_opt(secs, 0)
        .single()
        .unwrap_or_else(|| chrono::Local.timestamp_opt(0, 0).single().unwrap_or_default())
        .date_naive()
}

/// unix seconds of local midnight on the given day
fn local_midnight(secs: f64) -> f64 {
    let (y, m, d, _, _, _) = civil(secs as i64);
    local_day_bounds(y as i32, m, d).0 as f64
}

/// x ticks anchored to the LOCAL wall clock so sub-day steps land on
/// :00/:20/:40, hours on the hour and day steps on local midnight
/// (epoch-multiple ticks were offset by the +03:30 timezone)
fn time_ticks(x0: f64, x1: f64, step: f64) -> Vec<f64> {
    if !(step > 0.0) || !(x1 > x0) {
        return Vec::new();
    }
    let anchor = local_midnight(x0);
    let first = anchor + ((x0 - anchor) / step).ceil() * step;
    let mut out = Vec::new();
    let mut ts = first;
    let mut guard = 0;
    while ts <= x1 && guard < 100_000 {
        out.push(ts);
        ts += step;
        guard += 1;
    }
    out
}

fn fmt_time_axis(secs: f64, mode: AxisMode) -> String {
    let (y, m, d, hh, mm, ss) = civil(secs as i64);
    match mode {
        AxisMode::Time => format!("{:02}:{:02}:{:02}", hh, mm, ss),
        AxisMode::Hm => format!("{:02}:{:02}", hh, mm),
        AxisMode::DayTime => format!("{:02}-{:02} {:02}:{:02}", m, d, hh, mm),
        AxisMode::Date => format!("{:04}-{:02}-{:02}", y, m, d),
    }
}

fn fmt_time_tooltip(secs: f64) -> String {
    let (y, m, d, hh, mm, ss) = civil(secs as i64);
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", y, m, d, hh, mm, ss)
}

fn fmt_duration_compact(secs: i64) -> String {
    let s = secs.max(0);
    if s < 60 {
        format!("{}s", s)
    } else if s < 3600 {
        let m = s / 60;
        let rem = s % 60;
        if rem == 0 {
            format!("{}m", m)
        } else {
            format!("{}m {}s", m, rem)
        }
    } else if s < 86400 {
        let h = s / 3600;
        let m = (s % 3600) / 60;
        if m == 0 {
            format!("{}h", h)
        } else {
            format!("{}h {}m", h, m)
        }
    } else {
        let d = s / 86400;
        let h = (s % 86400) / 3600;
        if h == 0 {
            format!("{}d", d)
        } else {
            format!("{}d {}h", d, h)
        }
    }
}

fn fmt_selection_header(t0: f64, t1: f64) -> (String, String) {
    let lo = t0.min(t1).round() as i64;
    let hi = t0.max(t1).round() as i64;
    let (y0, m0, d0, hh0, mm0, ss0) = civil(lo);
    let (y1, m1, d1, hh1, mm1, ss1) = civil(hi);
    let range = if y0 == y1 && m0 == m1 && d0 == d1 {
        format!(
            "{:02}:{:02}:{:02} – {:02}:{:02}:{:02}",
            hh0, mm0, ss0, hh1, mm1, ss1
        )
    } else if y0 == y1 {
        format!(
            "{:02}-{:02} {:02}:{:02} – {:02}-{:02} {:02}:{:02}",
            m0, d0, hh0, mm0, m1, d1, hh1, mm1
        )
    } else {
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02} – {:04}-{:02}-{:02} {:02}:{:02}",
            y0, m0, d0, hh0, mm0, y1, m1, d1, hh1, mm1
        )
    };
    (range, fmt_duration_compact(hi - lo))
}

const MONTH_NAMES: [&str; 12] = [
    "JANUARY",
    "FEBRUARY",
    "MARCH",
    "APRIL",
    "MAY",
    "JUNE",
    "JULY",
    "AUGUST",
    "SEPTEMBER",
    "OCTOBER",
    "NOVEMBER",
    "DECEMBER",
];

fn days_in_month(y: i32, m: u32) -> u32 {
    use chrono::Datelike;
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    let first_next = chrono::NaiveDate::from_ymd_opt(ny, nm, 1).unwrap_or_default();
    let first_this = chrono::NaiveDate::from_ymd_opt(y, m, 1).unwrap_or_default();
    (first_next - first_this).num_days() as u32
}

/// GlassWire-style month calendar: click a day to view it, click a second
/// day to view the range between the two
fn calendar_body(ui: &mut egui::Ui, app: &mut PacketlyApp) {
    use chrono::Datelike;
    let t = app.theme();
    let now = chrono::Local::now();
    let today = (now.year(), now.month(), now.day());

    ui.horizontal(|ui| {
        if ui
            .add(
                egui::Button::new(egui::RichText::new("‹").size(14.0))
                    .fill(egui::Color32::TRANSPARENT),
            )
            .on_hover_text("Previous month")
            .clicked()
        {
            let (y, m) = app.cal_view;
            app.cal_view = if m == 1 { (y - 1, 12) } else { (y, m - 1) };
        }
        if ui
            .add(
                egui::Button::new(egui::RichText::new("›").size(14.0))
                    .fill(egui::Color32::TRANSPARENT),
            )
            .on_hover_text("Next month")
            .clicked()
        {
            let (y, m) = app.cal_view;
            app.cal_view = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
        }
        ui.add_space(6.0);
        ui.strong(
            egui::RichText::new(format!(
                "{} {}",
                MONTH_NAMES[(app.cal_view.1 - 1) as usize],
                app.cal_view.0
            ))
            .size(12.5),
        );
    });
    ui.add_space(2.0);

    // range to highlight: mid-selection shows the anchor, otherwise the
    // currently applied custom range
    let range_dates = match (app.cal_anchor, &app.sel) {
        (Some(a), _) => {
            let d = local_date_of(a);
            Some((d, d))
        }
        (None, RangeSel::Custom(f, t2)) => Some((local_date_of(*f), local_date_of(*t2))),
        _ => None,
    };

    let (vy, vm) = app.cal_view;
    let first_wd = chrono::NaiveDate::from_ymd_opt(vy, vm, 1)
        .map(|d| d.weekday().num_days_from_sunday())
        .unwrap_or(0);
    let dim = days_in_month(vy, vm);
    let light_theme = t.text.r() <= 128;

    egui::Grid::new("cal-grid")
        .spacing([2.0, 2.0])
        .min_col_width(34.0)
        .show(ui, |ui| {
            for wd in ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"] {
                ui.add_sized(
                    [34.0, 16.0],
                    egui::Label::new(egui::RichText::new(wd).size(10.5).color(t.dim)),
                );
            }
            ui.end_row();
            for _ in 0..first_wd {
                ui.add_sized([34.0, 22.0], egui::Label::new(egui::RichText::new("")));
            }
            let mut cell = first_wd;
            for d in 1..=dim {
                let (day0, day1) = local_day_bounds(vy, vm, d);
                let cur_date = chrono::NaiveDate::from_ymd_opt(vy, vm, d).unwrap_or_default();
                let (endpoint, in_range) = match range_dates {
                    Some((sd, ed)) => (cur_date == sd || cur_date == ed, cur_date > sd && cur_date < ed),
                    None => (false, false),
                };
                let is_today = (vy, vm, d) == today;
                let fill = if endpoint {
                    Some(t.accent)
                } else if in_range {
                    Some(t.card2)
                } else {
                    None
                };
                let txt = if endpoint {
                    if light_theme {
                        egui::Color32::WHITE
                    } else {
                        egui::Color32::from_rgb(15, 21, 36)
                    }
                } else if is_today {
                    t.in_c
                } else {
                    t.text
                };
                let mut btn =
                    egui::Button::new(egui::RichText::new(d.to_string()).size(11.5).color(txt));
                if let Some(f) = fill {
                    btn = btn.fill(f);
                }
                if ui.add_sized([34.0, 22.0], btn).clicked() {
                    match app.cal_anchor {
                        None => {
                            app.cal_anchor = Some(day0);
                            app.sel = RangeSel::Custom(day0, day1);
                        }
                        Some(a) if day0 > a => {
                            app.sel = RangeSel::Custom(a, day1);
                            app.cal_anchor = None;
                        }
                        Some(_) => {
                            app.cal_anchor = Some(day0);
                            app.sel = RangeSel::Custom(day0, day1);
                        }
                    }
                    let _ = app.tx.send(UiMsg::Refresh(
                        app.tab,
                        app.sel.clone(),
                        app.period,
                    ));
                }
                cell += 1;
                if cell % 7 == 0 {
                    ui.end_row();
                }
            }
        });
    ui.add_space(2.0);
    ui.weak(
        egui::RichText::new("Pick a day, then a second day for a range")
            .size(10.0)
            .color(t.dim),
    );
}

fn rel_time(ts: f64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    let s = (now - ts).max(0.0);
    if s < 60.0 {
        format!("{}s ago", s as i64)
    } else if s < 3600.0 {
        format!("{}m ago", (s / 60.0) as i64)
    } else if s < 86400.0 {
        format!("{}h ago", (s / 3600.0) as i64)
    } else {
        format!("{}d ago", (s / 86400.0) as i64)
    }
}

fn nice_step(v: f64) -> f64 {
    if !(v > 0.0) {
        return 1.0;
    }
    let e = 10f64.powf(v.log10().floor());
    let m = v / e;
    let s = if m <= 1.0 {
        1.0
    } else if m <= 2.0 {
        2.0
    } else if m <= 2.5 {
        2.5
    } else if m <= 5.0 {
        5.0
    } else {
        10.0
    };
    s * e
}

fn nice_ceil(v: f64) -> f64 {
    if !(v > 0.0) {
        return 1.0;
    }
    let e = 10f64.powf(v.log10().floor());
    let m = v / e;
    let s = if m <= 1.0 {
        1.0
    } else if m <= 2.0 {
        2.0
    } else if m <= 2.5 {
        2.5
    } else if m <= 5.0 {
        5.0
    } else {
        10.0
    };
    s * e
}

fn moving_avg(pts: &[[f64; 2]], radius: usize) -> Vec<[f64; 2]> {
    if radius == 0 || pts.is_empty() {
        return pts.to_vec();
    }
    let n = pts.len();
    let mut pre = vec![0.0_f64; n + 1];
    for i in 0..n {
        pre[i + 1] = pre[i] + pts[i][1];
    }
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let a = i.saturating_sub(radius);
        let b = (i + radius).min(n - 1);
        let v = (pre[b + 1] - pre[a]) / ((b - a + 1) as f64);
        out.push([pts[i][0], v]);
    }
    out
}

fn smooth(pts: &[[f64; 2]], max_out: usize) -> Vec<[f64; 2]> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    // Bound control points on high-count spans (24h/7d) using per-bin peak
    // selection so Catmull-Rom never skips over a narrow spike.
    let sampled_buf: Vec<[f64; 2]>;
    let ctrl: &[[f64; 2]] = if pts.len() > 600 {
        let target_ctrl = 480usize;
        let n = pts.len();
        sampled_buf = (0..target_ctrl)
            .map(|i| {
                let lo = i * n / target_ctrl;
                let hi = (((i + 1) * n) / target_ctrl).max(lo + 1).min(n);
                let mut best = pts[lo];
                for &pt in &pts[lo..hi] {
                    if pt[1] > best[1] {
                        best = pt;
                    }
                }
                best
            })
            .collect();
        &sampled_buf
    } else {
        pts
    };
    let bins = ((max_out as f64) / (ctrl.len() as f64)).ceil().clamp(1.0, 12.0) as usize;
    let mut out = Vec::with_capacity(ctrl.len() * bins + 1);
    for i in 0..ctrl.len() - 1 {
        let p0 = ctrl[i.saturating_sub(1)];
        let p1 = ctrl[i];
        let p2 = ctrl[i + 1];
        let p3 = ctrl[(i + 2).min(ctrl.len() - 1)];
        for s in 0..bins {
            let t = s as f64 / bins as f64;
            let t2 = t * t;
            let t3 = t2 * t;
            let x = 0.5
                * ((2.0 * p1[0])
                    + (-p0[0] + p2[0]) * t
                    + (2.0 * p0[0] - 5.0 * p1[0] + 4.0 * p2[0] - p3[0]) * t2
                    + (-p0[0] + 3.0 * p1[0] - 3.0 * p2[0] + p3[0]) * t3);
            let y = (0.5
                * ((2.0 * p1[1])
                    + (-p0[1] + p2[1]) * t
                    + (2.0 * p0[1] - 5.0 * p1[1] + 4.0 * p2[1] - p3[1]) * t2
                    + (-p0[1] + 3.0 * p1[1] - 3.0 * p2[1] + p3[1]) * t3))
                .max(0.0);
            out.push([x, y]);
        }
    }
    out.push(*ctrl.last().unwrap());
    out
}

/// Clip a sorted curve to [vx0, vx1] with exact linear interpolation at the
/// viewport edges, applying peak-normalization scale `k` and manual `cap`.
fn clip_and_scale(pts: &[[f64; 2]], vx0: f64, vx1: f64, k: f64, cap: f64) -> Vec<[f64; 2]> {
    if pts.is_empty() || vx1 <= vx0 {
        return Vec::new();
    }
    let n = pts.len();
    let mut out = Vec::with_capacity(n.min(1600));
    let start = pts.partition_point(|p| p[0] < vx0);
    if start > 0 && start < n {
        let a = pts[start - 1];
        let b = pts[start];
        let dx = b[0] - a[0];
        let t = if dx > 0.0 {
            ((vx0 - a[0]) / dx).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let y = a[1] + (b[1] - a[1]) * t;
        out.push([vx0, (y * k).min(cap).max(0.0)]);
    } else if start == 0 && pts[0][0] > vx0 {
        out.push([vx0, (pts[0][1] * k).min(cap).max(0.0)]);
    }
    let mut end = start;
    while end < n && pts[end][0] <= vx1 {
        out.push([pts[end][0], (pts[end][1] * k).min(cap).max(0.0)]);
        end += 1;
    }
    if end > 0 && end < n {
        let a = pts[end - 1];
        let b = pts[end];
        let dx = b[0] - a[0];
        let t = if dx > 0.0 {
            ((vx1 - a[0]) / dx).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let y = a[1] + (b[1] - a[1]) * t;
        out.push([vx1, (y * k).min(cap).max(0.0)]);
    } else if end == n && pts[n - 1][0] < vx1 {
        out.push([vx1, (pts[n - 1][1] * k).min(cap).max(0.0)]);
    }
    out
}

fn traffic_ver(tr: &TrafficData) -> u64 {
    let last_ts = tr.rows.last().map(|r| r.0 as u64).unwrap_or(0);
    let last_sum = tr
        .rows
        .last()
        .map(|r| (r.2 + r.3).to_bits())
        .unwrap_or(0);
    (tr.rows.len() as u64)
        .wrapping_mul(31)
        .wrapping_add(tr.to as u64)
        .wrapping_mul(31)
        .wrapping_add(tr.from as u64)
        .wrapping_mul(31)
        .wrapping_add(last_ts)
        .wrapping_mul(31)
        .wrapping_add(last_sum)
}

fn http_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(2))
            .timeout(Duration::from_secs(5))
            .build()
    })
}

fn api_token_path() -> std::path::PathBuf {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".to_string());
    std::path::Path::new(&base)
        .join("Packetly")
        .join("api-token")
}

fn load_api_token(force_reload: bool) -> Option<String> {
    static CACHE: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    let lock = CACHE.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().unwrap();
    if force_reload || guard.is_none() {
        let tok = std::fs::read_to_string(api_token_path())
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        *guard = tok;
    }
    guard.clone()
}

fn with_auth(req: ureq::Request, tok: Option<&str>) -> ureq::Request {
    if let Some(t) = tok {
        req.set("Authorization", &format!("Bearer {}", t))
    } else {
        req
    }
}

fn api_call<F>(make: F) -> Result<ureq::Response, String>
where
    F: Fn(&ureq::Agent, Option<&str>) -> Result<ureq::Response, ureq::Error>,
{
    let agent = http_agent();
    let tok = load_api_token(false);
    match make(agent, tok.as_deref()) {
        Ok(resp) => Ok(resp),
        Err(ureq::Error::Status(401, _)) => {
            let tok2 = load_api_token(true);
            if tok2 != tok {
                make(agent, tok2.as_deref()).map_err(|e| e.to_string())
            } else {
                Err("401 Unauthorized (collector token mismatch)".to_string())
            }
        }
        Err(e) => Err(e.to_string()),
    }
}

fn api_get(url: &str, timeout: Duration) -> Result<ureq::Response, String> {
    api_call(|agent, tok| with_auth(agent.get(url).timeout(timeout), tok).call())
}

fn api_post_json(url: &str, body: &serde_json::Value) -> Result<serde_json::Value, String> {
    let resp = api_call(|agent, tok| {
        with_auth(agent.post(url).timeout(Duration::from_secs(5)), tok).send_json(body.clone())
    })?;
    resp.into_json::<serde_json::Value>()
        .map_err(|e| e.to_string())
}

fn api_post_empty(url: &str) -> Result<(), String> {
    api_call(|agent, tok| with_auth(agent.post(url).timeout(Duration::from_secs(5)), tok).call())
        .map(|_| ())
}

fn api_delete(url: &str) -> Result<(), String> {
    api_call(|agent, tok| {
        with_auth(agent.delete(url).timeout(Duration::from_secs(5)), tok).call()
    })
    .map(|_| ())
}

fn fetch_json(url: &str) -> Result<serde_json::Value, String> {
    let resp = api_get(url, Duration::from_secs(5))?;
    resp.into_json::<serde_json::Value>()
        .map_err(|e| e.to_string())
}

fn parse_group(d: &serde_json::Value) -> GroupData {
    let mut names = HashMap::new();
    if let Some(m) = d["data"]["keyNames"].as_object() {
        for (k, v) in m {
            if let Ok(id) = k.parse::<i64>() {
                names.insert(id, v.as_str().unwrap_or("?").to_string());
            }
        }
    }
    let mut rows = Vec::new();
    if let Some(arr) = d["data"]["rows"].as_array() {
        for r in arr {
            if r.as_array().map_or(false, |a| a.len() == 4) {
                rows.push((
                    r[0].as_f64().unwrap_or(0.0),
                    r[1].as_i64().unwrap_or(0),
                    r[2].as_f64().unwrap_or(0.0),
                    r[3].as_f64().unwrap_or(0.0),
                ));
            }
        }
    }
    GroupData {
        from: d["from"].as_f64().unwrap_or(0.0),
        to: d["to"].as_f64().unwrap_or(0.0),
        rows,
        names,
    }
}

fn fetch_traffic(q: &str) -> Result<TrafficData, String> {
    // Request aggregate per-bucket totals (10x-30x smaller & faster than breakdown=apps)
    let t = fetch_json(&format!("{}/api/traffic?{}", API, q))?;
    let mut rows = Vec::new();
    if let Some(arr) = t["data"]["totals"].as_array() {
        rows.reserve(arr.len());
        for r in arr {
            if r.as_array().map_or(false, |a| a.len() >= 3) {
                rows.push((
                    r[0].as_f64().unwrap_or(0.0),
                    0_i64,
                    r[1].as_f64().unwrap_or(0.0),
                    r[2].as_f64().unwrap_or(0.0),
                ));
            }
        }
    } else if let Some(arr) = t["data"]["rows"].as_array() {
        rows.reserve(arr.len());
        for r in arr {
            if r.as_array().map_or(false, |a| a.len() == 4) {
                rows.push((
                    r[0].as_f64().unwrap_or(0.0),
                    r[1].as_i64().unwrap_or(0),
                    r[2].as_f64().unwrap_or(0.0),
                    r[3].as_f64().unwrap_or(0.0),
                ));
            }
        }
    }
    Ok(TrafficData {
        from: t["from"].as_f64().unwrap_or(0.0),
        to: t["to"].as_f64().unwrap_or(0.0),
        tier: t["tier"].as_str().unwrap_or("").to_string(),
        rows,
        names: HashMap::new(),
    })
}

fn parse_event_row(e: &serde_json::Value) -> EventRow {
    EventRow {
        id: e["id"].as_i64().unwrap_or(0),
        ts: e["ts"].as_f64().unwrap_or(0.0),
        kind: e["type"].as_i64().unwrap_or(0),
        app_id: e["appId"].as_i64(),
        app_name: e["appName"].as_str().map(|s| s.to_string()),
        data: e["data"].as_str().unwrap_or("").to_string(),
    }
}

fn parse_appinfo(d: &serde_json::Value, app_id: i64, f: i64, t: i64) -> AppDetail {
    AppDetail {
        app_id,
        name: clean_app_display(d["name"].as_str().unwrap_or("?")),
        path: d["path"].as_str().map(|x| x.to_string()),
        publisher: d["publisher"].as_str().map(|x| x.to_string()),
        version: d["version"].as_str().map(|x| x.to_string()),
        in_bytes: d["inBytes"].as_f64().unwrap_or(0.0),
        out_bytes: d["outBytes"].as_f64().unwrap_or(0.0),
        alert_count: d["alertCount"].as_i64().unwrap_or(0),
        hosts: d["hosts"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .map(|h| AppHostRow {
                        label: h["hostname"]
                            .as_str()
                            .map(|x| x.to_string())
                            .unwrap_or_else(|| h["ip"].as_str().unwrap_or("?").to_string()),
                        region: h["region"].as_str().map(|x| x.to_string()),
                        in_bytes: h["inBytes"].as_f64().unwrap_or(0.0),
                        out_bytes: h["outBytes"].as_f64().unwrap_or(0.0),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        alerts: d["alerts"]
            .as_array()
            .map(|arr| arr.iter().map(parse_event_row).collect())
            .unwrap_or_default(),
        range: (f, t),
    }
}

fn query_startup() -> bool {
    let mut cmd = std::process::Command::new("schtasks");
    cmd.args(["/query", "/tn", "Packetly"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.output().map(|o| o.status.success()).unwrap_or(false)
}

/// Enable/disable the logon task. Spawns an elevated process (UAC prompt)
/// because a highest-privilege task can only be registered elevated.
fn set_startup(enable: bool) -> bool {
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("packetly.exe")))
        .filter(|p| p.exists())
        .unwrap_or_else(|| {
            std::path::Path::new(
                &std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".to_string()),
            )
            .join("Packetly")
            .join("packetly.exe")
        });
    if !exe.exists() {
        return false;
    }
    let arg = if enable { "--install-autostart" } else { "--uninstall-autostart" };
    let mut cmd = std::process::Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-WindowStyle",
        "Hidden",
        "-Command",
        &format!(
            "Start-Process -FilePath '{}' -ArgumentList '{}' -Verb RunAs -Wait | Out-Null",
            exe.display(),
            arg
        ),
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.status().map(|st| st.success()).unwrap_or(false)
}

#[derive(Clone, Default)]
struct SettingsSnapshot {
    geoip: bool,
    notifications: bool,
    mmdb_loaded: bool,
    mmdb_type: Option<String>,
    mmdb_err: Option<String>,
    db_bytes: Option<u64>,
    wal_bytes: Option<u64>,
}

fn apply_settings_snapshot(f: &mut UiFlags, st: Option<SettingsSnapshot>) {
    match st {
        Some(s) => {
            f.geoip_state = Some(s.geoip);
            f.notifications_state = Some(s.notifications);
            f.mmdb_loaded = s.mmdb_loaded;
            f.mmdb_type = s.mmdb_type;
            f.mmdb_err = s.mmdb_err;
            f.storage_db_bytes = s.db_bytes;
            f.storage_wal_bytes = s.wal_bytes;
        }
        None => {
            f.geoip_state = None;
            f.notifications_state = None;
        }
    }
}

fn fetch_settings_state() -> Option<SettingsSnapshot> {
    let d = fetch_json(&format!("{}/api/settings", API)).ok()?;
    Some(SettingsSnapshot {
        geoip: d["geoip"].as_bool().unwrap_or(false),
        notifications: d["notifications"].as_bool().unwrap_or(false),
        mmdb_loaded: d["geoipMmdbLoaded"].as_bool().unwrap_or(false),
        mmdb_type: d["geoipMmdbType"].as_str().map(|s| s.to_string()),
        mmdb_err: d["geoipMmdbError"].as_str().map(|s| s.to_string()),
        db_bytes: d["storage"]["dbBytes"].as_u64(),
        wal_bytes: d["storage"]["walBytes"].as_u64(),
    })
}

fn set_geoip_state(enable: bool) -> Option<SettingsSnapshot> {
    let body = serde_json::json!({ "geoip": enable });
    api_post_json(&format!("{}/api/settings", API), &body).ok()?;
    fetch_settings_state()
}

fn set_notifications_state(enable: bool) -> Option<SettingsSnapshot> {
    let body = serde_json::json!({ "notifications": enable });
    api_post_json(&format!("{}/api/settings", API), &body).ok()?;
    fetch_settings_state()
}

fn reload_geoip_mmdb() -> (bool, Option<String>, Option<String>) {
    match api_post_json(&format!("{}/api/settings/geoip-mmdb", API), &serde_json::json!({})) {
        Ok(d) => (
            d["loaded"].as_bool().unwrap_or(false),
            d["databaseType"].as_str().map(|s| s.to_string()),
            d["error"].as_str().map(|s| s.to_string()),
        ),
        Err(e) => (false, None, Some(e)),
    }
}

fn compact_storage() -> Result<(u64, u64, u64, u64), String> {
    let d = api_post_json(&format!("{}/api/maintenance/compact", API), &serde_json::json!({}))?;
    Ok((
        d["beforeDbBytes"].as_u64().unwrap_or(0),
        d["beforeWalBytes"].as_u64().unwrap_or(0),
        d["afterDbBytes"].as_u64().unwrap_or(0),
        d["afterWalBytes"].as_u64().unwrap_or(0),
    ))
}

fn open_packetly_data_folder() {
    let dir = std::env::var("LOCALAPPDATA")
        .map(|base| std::path::PathBuf::from(base).join("Packetly"))
        .unwrap_or_else(|_| std::path::PathBuf::from("."));
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::process::Command::new("explorer.exe").arg(&dir).spawn();
}

fn fetch_snapshot(
    tab: &Tab,
    sel: &RangeSel,
    period: UsagePeriod,
    prev: Option<&Snapshot>,
    tick: u64,
) -> Snapshot {
    let mut snap = prev.cloned().unwrap_or_default();
    snap.error = None;
    if tick == 0 {
        snap.scrub_lanwan = None;
    }
    let q = sel.query();
    let full_meta = !matches!(tab, Tab::Graph) || tick == 0 || tick % 5 == 0 || prev.is_none();

    match fetch_traffic(&q) {
        Ok(t) => snap.traffic = Some(t),
        Err(e) => {
            snap.error = Some(e);
            snap.status_ok = false;
            return snap;
        }
    }

    // Apps & hosts lists are only displayed on the Traffic tab — skip them on
    // Traffic Monitor so live 1-second polling stays sub-5ms.
    if matches!(tab, Tab::Traffic) {
        if let Ok(d) = fetch_json(&format!("{}/api/apps?{}&limit=100", API, q)) {
            if let Some(arr) = d["apps"].as_array() {
                snap.apps = arr
                    .iter()
                    .map(|a| AppRow {
                        id: a["id"].as_i64().unwrap_or(0),
                        name: clean_app_display(a["name"].as_str().unwrap_or("?")),
                        icon: None,
                        in_bytes: a["inBytes"].as_f64().unwrap_or(0.0),
                        out_bytes: a["outBytes"].as_f64().unwrap_or(0.0),
                    })
                    .collect();
            }
        }
        if let Ok(d) = fetch_json(&format!("{}/api/hosts?{}&limit=120", API, q)) {
            if let Some(arr) = d["hosts"].as_array() {
                snap.hosts = arr
                    .iter()
                    .map(|h| HostRow {
                        label: h["hostname"]
                            .as_str()
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| h["ip"].as_str().unwrap_or("?").to_string()),
                        region: h["region"].as_str().map(|s| s.to_string()),
                        in_bytes: h["inBytes"].as_f64().unwrap_or(0.0),
                        out_bytes: h["outBytes"].as_f64().unwrap_or(0.0),
                    })
                    .collect();
            }
        }
    } else if let Some(p) = prev {
        snap.apps = p.apps.clone();
        snap.hosts = p.hosts.clone();
    }

    if let Ok(d) = fetch_json(&format!("{}/api/traffic?{}&group=lan", API, q)) {
        snap.lanwan = LanWan {
            lan_in: d["lanIn"].as_f64().unwrap_or(0.0),
            lan_out: d["lanOut"].as_f64().unwrap_or(0.0),
            wan_in: d["wanIn"].as_f64().unwrap_or(0.0),
            wan_out: d["wanOut"].as_f64().unwrap_or(0.0),
            live_in_bps: d["liveInBps"].as_f64().unwrap_or(0.0),
            live_out_bps: d["liveOutBps"].as_f64().unwrap_or(0.0),
        };
    } else if let Some(p) = prev {
        snap.lanwan = p.lanwan;
    }

    if full_meta || matches!(tab, Tab::Alerts) {
        if let Ok(d) = fetch_json(&format!("{}/api/alerts/muted", API)) {
            if let Some(arr) = d["mutedAppIds"].as_array() {
                snap.muted_apps = arr.iter().filter_map(|v| v.as_i64()).collect();
            }
        }
    } else if let Some(p) = prev {
        snap.muted_apps = p.muted_apps.clone();
    }

    if full_meta {
        if let Ok(d) = fetch_json(&format!("{}/api/status", API)) {
            snap.collector = d["collector"]
                .as_str()
                .unwrap_or("")
                .split(" (")
                .next()
                .unwrap_or("")
                .to_string();
            snap.status_ok = true;
            snap.app_version = d["version"].as_str().unwrap_or("?").to_string();
        }
    } else if let Some(p) = prev {
        snap.collector = p.collector.clone();
        snap.status_ok = p.status_ok;
        snap.app_version = p.app_version.clone();
    }

    match tab {
        Tab::Graph => {
            if full_meta {
                if let Ok(d) = fetch_json(&format!("{}/api/events?limit=100", API)) {
                    snap.unseen = d["unseen"].as_i64().unwrap_or(0);
                    snap.events_seen_id = d["seenId"].as_i64().unwrap_or(0);
                    if let Some(arr) = d["events"].as_array() {
                        snap.events = arr.iter().map(parse_event_row).collect();
                    }
                }
            } else if let Some(p) = prev {
                snap.events = p.events.clone();
                snap.events_seen_id = p.events_seen_id;
                snap.unseen = p.unseen;
            }
        }
        Tab::Traffic => {
            if full_meta {
                if let Ok(d) = fetch_json(&format!("{}/api/events?limit=1", API)) {
                    snap.unseen = d["unseen"].as_i64().unwrap_or(0);
                    snap.events_seen_id = d["seenId"].as_i64().unwrap_or(0);
                }
            } else if let Some(p) = prev {
                snap.events = p.events.clone();
                snap.events_seen_id = p.events_seen_id;
                snap.unseen = p.unseen;
            }
            if let Ok(d) = fetch_json(&format!("{}/api/traffic?{}&group=type", API, q)) {
                snap.type_data = Some(parse_group(&d));
            }
            if let Ok(d) = fetch_json(&format!("{}/api/traffic?{}&group=country", API, q)) {
                snap.country_data = Some(parse_group(&d));
            }
        }
        Tab::Usage => {
            if full_meta {
                if let Ok(d) = fetch_json(&format!("{}/api/events?limit=1", API)) {
                    snap.unseen = d["unseen"].as_i64().unwrap_or(0);
                    snap.events_seen_id = d["seenId"].as_i64().unwrap_or(0);
                }
            } else if let Some(p) = prev {
                snap.events = p.events.clone();
                snap.events_seen_id = p.events_seen_id;
                snap.unseen = p.unseen;
            }
            let usage_q = if let Some(span) = period.span() {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                let f = if span == 0 { 0 } else { now - span };
                format!("from={}&to={}", f, now)
            } else if period == UsagePeriod::Custom {
                match sel {
                    RangeSel::Custom(f, t) => format!("from={}&to={}", f, t),
                    _ => "period=today".to_string(),
                }
            } else {
                format!("period={}", period.key())
            };
            if let Ok(d) = fetch_json(&format!("{}/api/usage?{}", API, usage_q)) {
                snap.usage_total = d["total"].as_f64().unwrap_or(0.0);
                snap.usage_range = (
                    d["start"].as_i64().unwrap_or(0),
                    d["now"].as_i64().unwrap_or(0),
                );
                let mut sum_in = 0.0_f64;
                let mut sum_out = 0.0_f64;
                if let Some(arr) = d["perApp"].as_array() {
                    snap.usage_per_app = arr
                        .iter()
                        .take(100)
                        .map(|a| {
                            let total = a["bytes"].as_f64().unwrap_or(0.0);
                            let in_b = a["inBytes"].as_f64().unwrap_or(total);
                            let out_b = a["outBytes"].as_f64().unwrap_or(0.0);
                            sum_in += in_b;
                            sum_out += out_b;
                            UsageAppRow {
                                id: a["appId"].as_i64().unwrap_or(0),
                                name: clean_app_display(a["name"].as_str().unwrap_or("?")),
                                in_bytes: in_b,
                                out_bytes: out_b,
                                total_bytes: total,
                            }
                        })
                        .collect();
                }
                snap.usage_in = d["inBytes"].as_f64().unwrap_or(sum_in);
                snap.usage_out = d["outBytes"].as_f64().unwrap_or(sum_out);
            }
            if let Ok(d) = fetch_json(&format!("{}/api/quotas", API)) {
                if let Some(arr) = d["quotas"].as_array() {
                    snap.quotas = arr
                        .iter()
                        .map(|q| QuotaRow {
                            app_id: q["appId"].as_i64(),
                            app_name: clean_app_display(q["appName"].as_str().unwrap_or("All apps")),
                            period: q["period"].as_str().unwrap_or("daily").to_string(),
                            limit: q["limitBytes"].as_f64().unwrap_or(1.0),
                            used: q["usedBytes"].as_f64().unwrap_or(0.0),
                            ratio: q["ratio"].as_f64().unwrap_or(0.0),
                        })
                        .collect();
                }
            }
            if let Ok(d) = fetch_json(&format!("{}/api/apps?range=30d&limit=500", API)) {
                if let Some(arr) = d["apps"].as_array() {
                    snap.all_apps = arr
                        .iter()
                        .map(|a| {
                            (
                                a["id"].as_i64().unwrap_or(0),
                                clean_app_display(a["name"].as_str().unwrap_or("?")),
                            )
                        })
                        .collect();
                }
            }
        }
        Tab::Alerts => {
            if let Ok(d) = fetch_json(&format!("{}/api/events?limit=500", API)) {
                snap.unseen = d["unseen"].as_i64().unwrap_or(0);
                snap.events_seen_id = d["seenId"].as_i64().unwrap_or(0);
                if let Some(arr) = d["events"].as_array() {
                    snap.events = arr.iter().map(parse_event_row).collect();
                }
            } else if let Some(p) = prev {
                snap.events = p.events.clone();
                snap.events_seen_id = p.events_seen_id;
                snap.unseen = p.unseen;
            }
        }
    }
    snap
}

fn tier_bucket(tier: &str) -> f64 {
    match tier {
        "traffic_60s" => 60.0,
        "traffic_3600s" => 3600.0,
        "traffic_86400s" => 86400.0,
        _ => 1.0,
    }
}

/// Choose a clean human-friendly display bucket multiplier when raw buckets
/// exceed 360 points (e.g. 24h -> 5m = 288 bins, 7d -> 30m = 336 bins,
/// 30d -> 3h = 240 bins). Summing raw buckets into ~180–340 display bins
/// preserves sustained upload/download volume balance and sculpted organic
/// peak detail without over-smoothing or flattening steady transfers.
fn rebin_factor(raw_n: usize, raw_bucket: f64) -> usize {
    if raw_n <= 360 {
        return 1;
    }
    let choices: &[usize] = if raw_bucket <= 1.5 {
        &[1, 2, 5, 10, 15, 30, 60]
    } else if raw_bucket <= 90.0 {
        &[1, 2, 5, 10, 15, 30, 60]
    } else if raw_bucket <= 5400.0 {
        &[1, 2, 3, 6, 12, 24]
    } else {
        &[1, 2, 7, 14, 30]
    };
    for &f in choices {
        if (raw_n + f - 1) / f <= 360 {
            return f;
        }
    }
    ((raw_n + 359) / 360).max(1)
}

fn pivot(traffic: &TrafficData, in_c: egui::Color32, out_c: egui::Color32) -> Pivot {
    let mut p = Pivot::default();
    let raw_bucket = tier_bucket(&traffic.tier);
    // Only trim leading empty space on unbounded ("All Time") queries where from == 0;
    // bounded ranges (5m, 3h, 24h, 7d, 30d, Custom) keep a rock-steady x0..x1 grid so
    // idle periods at the left edge never shift the viewport span or stretch the curve.
    let mut raw_x0 = if traffic.from <= 0.0 {
        let first = traffic.rows.first().map(|r| r.0).unwrap_or(traffic.from);
        ((first - raw_bucket).max(0.0) / raw_bucket).ceil() * raw_bucket
    } else {
        (traffic.from / raw_bucket).ceil() * raw_bucket
    };
    if traffic.to <= raw_x0 {
        raw_x0 = (traffic.from / raw_bucket).ceil() * raw_bucket;
    }
    let raw_n = (((traffic.to - raw_x0) / raw_bucket).floor() as usize + 1).min(25000);
    if raw_n == 0 {
        return p;
    }

    let factor = rebin_factor(raw_n, raw_bucket);
    let bucket = raw_bucket * factor as f64;
    let x0 = (raw_x0 / bucket).floor() * bucket;
    let n = (((traffic.to - x0) / bucket).floor() as usize + 1).clamp(1, 25000);
    p.bucket = bucket;
    p.x0 = x0;
    p.x1 = x0 + (n - 1) as f64 * bucket;
    p.n = n;

    let mut down = vec![0.0_f64; n];
    let mut up = vec![0.0_f64; n];
    for (ts, _app, i, o) in &traffic.rows {
        if *ts < x0 - raw_bucket * 0.5 {
            continue;
        }
        let idx = ((*ts - x0) / bucket).floor() as isize;
        if idx >= 0 && (idx as usize) < n {
            down[idx as usize] += i;
            up[idx as usize] += o;
        }
    }

    // Normalize every display bucket to bytes/sec so all time ranges (5m..All)
    // share one consistent speed scale (never cryptic /m, /5m, or /30m units).
    let inv_bucket = 1.0 / bucket.max(1.0);
    for i in 0..n {
        down[i] *= inv_bucket;
        up[i] *= inv_bucket;
    }

    // raw display-bucket peak -> basis of the y-scale (on live 1s tier exclude
    // the unflushed tail [n-2..n] so in-progress writes never jitter the Y scale)
    let peak_end = if bucket <= 1.5 && n > 6 { n - 2 } else { n };
    let mut y_max = 0.0_f64;
    for i in 0..peak_end {
        y_max = y_max.max(down[i]).max(up[i]);
    }
    p.y_max = y_max;
    p.series = vec![
        Series {
            name: "Upload".to_string(),
            color: out_c,
            points: (0..n).map(|i| [x0 + i as f64 * bucket, up[i]]).collect(),
        },
        Series {
            name: "Download".to_string(),
            color: in_c,
            points: (0..n)
                .map(|i| [x0 + i as f64 * bucket, down[i]])
                .collect(),
        },
    ];
    p
}

/// Build stacked cumulative `(cum_down, cum_total, peak_total)` series in total bytes
/// across `[view_x0 .. view_x1]` from bytes/sec display buckets.
fn build_cumulative_series(
    down_bps: &[[f64; 2]],
    up_bps: &[[f64; 2]],
    bucket: f64,
    view_x0: f64,
    view_x1: f64,
) -> (Vec<[f64; 2]>, Vec<[f64; 2]>, f64) {
    let n = down_bps.len().min(up_bps.len());
    if n == 0 {
        return (Vec::new(), Vec::new(), 0.0);
    }
    let scale = bucket.max(1.0);
    let mut cum_dn = Vec::with_capacity(n);
    let mut cum_tot = Vec::with_capacity(n);
    let mut acc_dn = 0.0_f64;
    let mut acc_up = 0.0_f64;
    let eps = scale * 0.5;
    for i in 0..n {
        let ts = down_bps[i][0];
        if ts < view_x0 - eps || ts > view_x1 + eps {
            continue;
        }
        acc_dn += down_bps[i][1].max(0.0) * scale;
        acc_up += up_bps[i][1].max(0.0) * scale;
        cum_dn.push([ts, acc_dn]);
        cum_tot.push([ts, acc_dn + acc_up]);
    }
    let peak = cum_tot.last().map(|p| p[1]).unwrap_or(0.0);
    (cum_dn, cum_tot, peak)
}

/// Monotone cubic Hermite interpolation (Fritsch-Carlson) for cumulative ramps:
/// smoothly rounds corners while guaranteeing non-decreasing output with zero overshoot.
fn smooth_monotonic(pts: &[[f64; 2]], max_out: usize) -> Vec<[f64; 2]> {
    let n = pts.len();
    if n < 2 {
        return pts.to_vec();
    }
    let steps = ((max_out / (n - 1).max(1)).max(1)).min(10);
    if steps <= 1 {
        return pts.to_vec();
    }
    let mut deltas = vec![0.0_f64; n - 1];
    for i in 0..(n - 1) {
        let dx = (pts[i + 1][0] - pts[i][0]).max(1e-9);
        deltas[i] = ((pts[i + 1][1] - pts[i][1]) / dx).max(0.0);
    }
    let mut m = vec![0.0_f64; n];
    m[0] = deltas[0];
    m[n - 1] = deltas[n - 2];
    for i in 1..(n - 1) {
        if deltas[i - 1] <= 0.0 || deltas[i] <= 0.0 {
            m[i] = 0.0;
        } else {
            m[i] = 0.5 * (deltas[i - 1] + deltas[i]);
        }
    }
    for i in 0..(n - 1) {
        let d = deltas[i];
        if d <= 0.0 {
            m[i] = 0.0;
            m[i + 1] = 0.0;
        } else {
            let a = m[i] / d;
            let b = m[i + 1] / d;
            let norm2 = a * a + b * b;
            if norm2 > 9.0 {
                let t = 3.0 / norm2.sqrt();
                m[i] = t * a * d;
                m[i + 1] = t * b * d;
            }
        }
    }
    let mut out = Vec::with_capacity((n - 1) * steps + 1);
    let mut running_max = pts[0][1];
    for i in 0..(n - 1) {
        let x0 = pts[i][0];
        let x1 = pts[i + 1][0];
        let y0 = pts[i][1];
        let y1 = pts[i + 1][1];
        let h = x1 - x0;
        for s in 0..steps {
            let u = s as f64 / steps as f64;
            let u2 = u * u;
            let u3 = u2 * u;
            let h00 = 2.0 * u3 - 3.0 * u2 + 1.0;
            let h10 = u3 - 2.0 * u2 + u;
            let h01 = -2.0 * u3 + 3.0 * u2;
            let h11 = u3 - u2;
            let y = (h00 * y0 + h10 * h * m[i] + h01 * y1 + h11 * h * m[i + 1])
                .clamp(y0, y1)
                .max(running_max);
            running_max = y;
            out.push([x0 + h * u, y]);
        }
    }
    let last = pts[n - 1];
    out.push([last[0], last[1].max(running_max)]);
    out
}

// ---- procedural country flags (painted shapes only: zero RAM/storage cost) ----

/// True when we can draw a small flag for this ISO-3166 alpha-2 code.
fn flag_known(code: &str) -> bool {
    matches!(
        code,
        "DE" | "FR" | "IT" | "NL" | "BE" | "RU" | "IE" | "AT" | "BG" | "HU" | "RO" | "PL"
            | "UA" | "EE" | "LT" | "LV" | "LU" | "US" | "GB" | "UK" | "CN" | "JP" | "TR"
            | "IR" | "IN" | "ES" | "PT" | "SE" | "NO" | "FI" | "DK" | "GR" | "CA" | "SG"
            | "KR" | "AU" | "BR" | "MY" | "AE" | "HK" | "PK" | "CH" | "CZ" | "TW" | "IL"
            | "MX" | "ZA" | "ID" | "TH" | "VN" | "SA" | "NZ" | "AR" | "CL" | "SK" | "HR"
            | "SI"
    )
}

/// Human-friendly country name for ISO-3166 alpha-2 codes.
fn country_name(code: &str) -> String {
    match code.trim().to_uppercase().as_str() {
        "" | "??" | "UNKNOWN" => "Unknown".to_string(),
        "LAN" => "Local Network".to_string(),
        "US" => "United States".to_string(),
        "GB" | "UK" => "United Kingdom".to_string(),
        "DE" => "Germany".to_string(),
        "FR" => "France".to_string(),
        "NL" => "Netherlands".to_string(),
        "IR" => "Iran".to_string(),
        "IE" => "Ireland".to_string(),
        "SG" => "Singapore".to_string(),
        "CN" => "China".to_string(),
        "JP" => "Japan".to_string(),
        "KR" => "South Korea".to_string(),
        "SE" => "Sweden".to_string(),
        "TR" => "Turkey".to_string(),
        "HK" => "Hong Kong".to_string(),
        "IN" => "India".to_string(),
        "RO" => "Romania".to_string(),
        "IT" => "Italy".to_string(),
        "ES" => "Spain".to_string(),
        "PT" => "Portugal".to_string(),
        "CA" => "Canada".to_string(),
        "AU" => "Australia".to_string(),
        "BR" => "Brazil".to_string(),
        "MY" => "Malaysia".to_string(),
        "AE" => "United Arab Emirates".to_string(),
        "PK" => "Pakistan".to_string(),
        "RU" => "Russia".to_string(),
        "PL" => "Poland".to_string(),
        "UA" => "Ukraine".to_string(),
        "CH" => "Switzerland".to_string(),
        "BE" => "Belgium".to_string(),
        "AT" => "Austria".to_string(),
        "CZ" => "Czechia".to_string(),
        "FI" => "Finland".to_string(),
        "NO" => "Norway".to_string(),
        "DK" => "Denmark".to_string(),
        "GR" => "Greece".to_string(),
        "BG" => "Bulgaria".to_string(),
        "HU" => "Hungary".to_string(),
        "EE" => "Estonia".to_string(),
        "LT" => "Lithuania".to_string(),
        "LV" => "Latvia".to_string(),
        "LU" => "Luxembourg".to_string(),
        "SK" => "Slovakia".to_string(),
        "SI" => "Slovenia".to_string(),
        "HR" => "Croatia".to_string(),
        "RS" => "Serbia".to_string(),
        "IS" => "Iceland".to_string(),
        "TW" => "Taiwan".to_string(),
        "IL" => "Israel".to_string(),
        "MX" => "Mexico".to_string(),
        "AR" => "Argentina".to_string(),
        "CL" => "Chile".to_string(),
        "ZA" => "South Africa".to_string(),
        "NZ" => "New Zealand".to_string(),
        "ID" => "Indonesia".to_string(),
        "VN" => "Vietnam".to_string(),
        "TH" => "Thailand".to_string(),
        "PH" => "Philippines".to_string(),
        "SA" => "Saudi Arabia".to_string(),
        _ => code.to_string(),
    }
}

fn traffic_type_label(name: &str) -> String {
    match name {
        "HTTPS" => "HTTPS (SSL/TLS)".to_string(),
        "HTTP" => "HTTP".to_string(),
        "DNS" => "Domain Name System (DNS)".to_string(),
        "mDNS" => "Multicast DNS (mDNS)".to_string(),
        "SSDP" => "SSDP (UPnP Discovery)".to_string(),
        "QUIC" => "QUIC (HTTP/3)".to_string(),
        "NTP" => "Network Time Protocol (NTP)".to_string(),
        "SSH" => "Secure Shell (SSH)".to_string(),
        "RDP" => "Remote Desktop (RDP)".to_string(),
        other => other.to_string(),
    }
}

fn is_local_host(host: &str) -> bool {
    let h = host.trim().to_lowercase();
    if h.starts_with("192.168.")
        || h.starts_with("10.")
        || h.starts_with("127.")
        || h.starts_with("169.254.")
        || h.starts_with("fe80:")
        || (h.contains(':') && (h.starts_with("fc") || h.starts_with("fd")))
        || h == "::1"
        || h == "localhost"
        || h == "..localmachine"
        || h.ends_with(".local")
        || h.ends_with(".lan")
        || h.ends_with(".bwrouter")
        || h.ends_with(".home")
        || h.ends_with(".internal")
    {
        return true;
    }
    if let Some(rest) = h.strip_prefix("172.") {
        if let Some(oct) = rest.split('.').next().and_then(|s| s.parse::<u8>().ok()) {
            if (16..=31).contains(&oct) {
                return true;
            }
        }
    }
    false
}

fn classify_sel_host(label: &str, region: Option<&str>) -> (RowIcon, String) {
    let trimmed = label.trim();
    let display = if trimmed.eq_ignore_ascii_case("..localmachine") {
        "Local Machine".to_string()
    } else {
        trimmed.to_string()
    };
    if let Some(rg) = region {
        let up = rg.trim().to_ascii_uppercase();
        if up == "LAN" {
            return (RowIcon::Lan, display);
        }
        if flag_known(&up) {
            return (RowIcon::Flag(up), display);
        }
    }
    if is_local_host(trimmed) {
        (RowIcon::Lan, display)
    } else {
        (RowIcon::Globe, display)
    }
}

/// Crisp painted Local Network (LAN) badge icon.
fn draw_lan_icon(p: &egui::Painter, rect: &egui::Rect) {
    let outer = egui::Color32::from_rgb(138, 162, 198);
    let screen = egui::Color32::from_rgb(36, 52, 78);
    let accent = egui::Color32::from_rgb(86, 200, 170);
    let body = egui::Rect::from_min_max(
        egui::Pos2::new(rect.left() + 1.0, rect.top() + 0.5),
        egui::Pos2::new(rect.right() - 1.0, rect.bottom() - 2.5),
    );
    p.rect_filled(body, 1.5, screen);
    p.rect_stroke(body, 1.5, egui::Stroke::new(1.1_f32, outer));
    p.rect_filled(
        egui::Rect::from_min_size(
            egui::Pos2::new(body.left() + 2.5, body.center().y - 1.0),
            egui::vec2((body.width() - 5.0).max(2.0), 2.0),
        ),
        1.0,
        accent,
    );
    let cx = rect.center().x;
    p.line_segment(
        [
            egui::Pos2::new(cx - 4.0, rect.bottom() - 0.5),
            egui::Pos2::new(cx + 4.0, rect.bottom() - 0.5),
        ],
        egui::Stroke::new(1.2_f32, outer),
    );
}

/// Crisp painted wireframe globe icon for unknown regions.
fn draw_globe_icon(p: &egui::Painter, rect: &egui::Rect, color: egui::Color32) {
    let c = rect.center();
    let r = (rect.width().min(rect.height()) * 0.44).max(3.5);
    let stroke = egui::Stroke::new(1.0_f32, color);
    p.circle_stroke(c, r, stroke);
    p.line_segment(
        [egui::Pos2::new(c.x - r, c.y), egui::Pos2::new(c.x + r, c.y)],
        stroke,
    );
    p.line_segment(
        [egui::Pos2::new(c.x, c.y - r), egui::Pos2::new(c.x, c.y + r)],
        stroke,
    );
}

fn hstripe(p: &egui::Painter, rect: &egui::Rect, frac: f32, y0: f32, color: egui::Color32) {
    let h = (rect.height() * frac).ceil().max(1.0);
    p.rect_filled(
        egui::Rect::from_min_size(
            egui::Pos2::new(rect.left(), rect.top() + rect.height() * y0),
            egui::vec2(rect.width(), h),
        ),
        0.0,
        color,
    );
}

fn vstripe(p: &egui::Painter, rect: &egui::Rect, frac: f32, x0: f32, color: egui::Color32) {
    let w = (rect.width() * frac).ceil().max(1.0);
    p.rect_filled(
        egui::Rect::from_min_size(
            egui::Pos2::new(rect.left() + rect.width() * x0, rect.top()),
            egui::vec2(w, rect.height()),
        ),
        0.0,
        color,
    );
}

fn disc(p: &egui::Painter, c: egui::Pos2, r: f32, color: egui::Color32) {
    p.circle_filled(c, r, color);
}

/// Draw a small simplified flag for `code` inside `rect`.
fn draw_flag(p: &egui::Painter, rect: &egui::Rect, code: &str) {
    use egui::Color32;
    let red = Color32::from_rgb(206, 60, 58);
    let white = Color32::from_rgb(240, 240, 240);
    let blue = Color32::from_rgb(46, 84, 165);
    let dark = Color32::from_rgb(28, 28, 30);
    let yellow = Color32::from_rgb(240, 200, 60);
    let green = Color32::from_rgb(52, 140, 90);
    let cx = egui::Pos2::new(rect.center().x, rect.center().y);
    match code {
        "DE" => {
            hstripe(p, rect, 1.0, 0.0, dark);
            hstripe(p, rect, 1.0 / 3.0, 1.0 / 3.0, red);
            hstripe(p, rect, 1.0 / 3.0, 2.0 / 3.0, yellow);
        }
        "FR" => {
            p.rect_filled(*rect, 0.0, blue);
            vstripe(p, rect, 1.0 / 3.0, 1.0 / 3.0, white);
            vstripe(p, rect, 1.0 / 3.0, 2.0 / 3.0, red);
        }
        "IT" => {
            p.rect_filled(*rect, 0.0, green);
            vstripe(p, rect, 1.0 / 3.0, 1.0 / 3.0, white);
            vstripe(p, rect, 1.0 / 3.0, 2.0 / 3.0, red);
        }
        "NL" => {
            hstripe(p, rect, 1.0, 0.0, red);
            hstripe(p, rect, 1.0 / 3.0, 1.0 / 3.0, white);
            hstripe(p, rect, 1.0 / 3.0, 2.0 / 3.0, blue);
        }
        "RU" => {
            p.rect_filled(*rect, 0.0, white);
            hstripe(p, rect, 1.0 / 3.0, 1.0 / 3.0, blue);
            hstripe(p, rect, 1.0 / 3.0, 2.0 / 3.0, red);
        }
        "IE" | "CI" => {
            p.rect_filled(*rect, 0.0, green);
            vstripe(p, rect, 1.0 / 3.0, 1.0 / 3.0, white);
            vstripe(p, rect, 1.0 / 3.0, 2.0 / 3.0, Color32::from_rgb(240, 140, 40));
        }
        "AT" => {
            p.rect_filled(*rect, 0.0, red);
            hstripe(p, rect, 1.0 / 3.0, 1.0 / 3.0, white);
            hstripe(p, rect, 1.0 / 3.0, 2.0 / 3.0, red);
        }
        "BG" => {
            p.rect_filled(*rect, 0.0, white);
            hstripe(p, rect, 2.0 / 3.0, 1.0 / 3.0, green);
            hstripe(p, rect, 1.0 / 3.0, 2.0 / 3.0, red);
        }
        "HU" => {
            p.rect_filled(*rect, 0.0, red);
            hstripe(p, rect, 1.0 / 3.0, 1.0 / 3.0, white);
            hstripe(p, rect, 1.0 / 3.0, 2.0 / 3.0, green);
        }
        "RO" => {
            p.rect_filled(*rect, 0.0, blue);
            vstripe(p, rect, 1.0 / 3.0, 1.0 / 3.0, yellow);
            vstripe(p, rect, 1.0 / 3.0, 2.0 / 3.0, red);
        }
        "PL" => {
            p.rect_filled(*rect, 0.0, white);
            hstripe(p, rect, 0.5, 0.5, red);
        }
        "UA" => {
            p.rect_filled(*rect, 0.0, blue);
            hstripe(p, rect, 0.5, 0.5, yellow);
        }
        "EE" => {
            p.rect_filled(*rect, 0.0, blue);
            hstripe(p, rect, 1.0 / 3.0, 1.0 / 3.0, dark);
            hstripe(p, rect, 1.0 / 3.0, 2.0 / 3.0, white);
        }
        "LT" => {
            p.rect_filled(*rect, 0.0, yellow);
            hstripe(p, rect, 1.0 / 3.0, 1.0 / 3.0, green);
            hstripe(p, rect, 1.0 / 3.0, 2.0 / 3.0, red);
        }
        "LV" => {
            p.rect_filled(*rect, 0.0, Color32::from_rgb(158, 48, 57));
            hstripe(p, rect, 0.22, 0.39, white);
        }
        "LU" => {
            p.rect_filled(*rect, 0.0, red);
            hstripe(p, rect, 1.0 / 3.0, 1.0 / 3.0, white);
            hstripe(p, rect, 1.0 / 3.0, 2.0 / 3.0, Color32::from_rgb(56, 168, 224));
        }
        "US" => {
            p.rect_filled(*rect, 0.0, white);
            let sh = rect.height() / 7.0;
            let mut i = 0;
            while i < 7 {
                p.rect_filled(
                    egui::Rect::from_min_size(
                        egui::Pos2::new(rect.left(), rect.top() + i as f32 * sh),
                        egui::vec2(rect.width(), sh.ceil().max(1.0)),
                    ),
                    0.0,
                    red,
                );
                i += 2;
            }
            let cw = rect.width() * 0.42;
            let ch = rect.height() * 4.0 / 7.0;
            p.rect_filled(
                egui::Rect::from_min_size(rect.left_top(), egui::vec2(cw, ch)),
                0.0,
                blue,
            );
        }
        "GB" | "UK" => {
            p.rect_filled(*rect, 0.0, blue);
            p.line_segment(
                [rect.left_top(), rect.right_bottom()],
                egui::Stroke::new(rect.height() * 0.18, white),
            );
            p.line_segment(
                [rect.right_top(), rect.left_bottom()],
                egui::Stroke::new(rect.height() * 0.18, white),
            );
            p.line_segment(
                [egui::Pos2::new(rect.center().x, rect.top()), egui::Pos2::new(rect.center().x, rect.bottom())],
                egui::Stroke::new(rect.height() * 0.28, white),
            );
            p.line_segment(
                [egui::Pos2::new(rect.left(), rect.center().y), egui::Pos2::new(rect.right(), rect.center().y)],
                egui::Stroke::new(rect.height() * 0.28, white),
            );
            p.line_segment(
                [egui::Pos2::new(rect.center().x, rect.top()), egui::Pos2::new(rect.center().x, rect.bottom())],
                egui::Stroke::new(rect.height() * 0.12, red),
            );
            p.line_segment(
                [egui::Pos2::new(rect.left(), rect.center().y), egui::Pos2::new(rect.right(), rect.center().y)],
                egui::Stroke::new(rect.height() * 0.12, red),
            );
        }
        "CN" => {
            p.rect_filled(*rect, 0.0, Color32::from_rgb(222, 41, 38));
            disc(p, egui::Pos2::new(rect.left() + rect.width() * 0.2, rect.top() + rect.height() * 0.3), rect.height() * 0.14, yellow);
        }
        "JP" => {
            p.rect_filled(*rect, 0.0, white);
            disc(p, cx, rect.height() * 0.3, Color32::from_rgb(188, 62, 74));
        }
        "TR" => {
            p.rect_filled(*rect, 0.0, red);
            disc(p, egui::Pos2::new(rect.center().x - rect.width() * 0.06, cx.y), rect.height() * 0.26, white);
            disc(p, egui::Pos2::new(rect.center().x - rect.width() * 0.02, cx.y), rect.height() * 0.2, red);
            disc(p, egui::Pos2::new(rect.center().x + rect.width() * 0.18, cx.y), rect.height() * 0.08, white);
        }
        "IR" => {
            p.rect_filled(*rect, 0.0, green);
            hstripe(p, rect, 1.0 / 3.0, 1.0 / 3.0, white);
            hstripe(p, rect, 1.0 / 3.0, 2.0 / 3.0, red);
        }
        "IN" => {
            p.rect_filled(*rect, 0.0, Color32::from_rgb(240, 140, 40));
            hstripe(p, rect, 1.0 / 3.0, 1.0 / 3.0, white);
            hstripe(p, rect, 1.0 / 3.0, 2.0 / 3.0, green);
            disc(p, cx, rect.height() * 0.14, Color32::from_rgb(30, 60, 140));
        }
        "ES" => {
            p.rect_filled(*rect, 0.0, red);
            hstripe(p, rect, 0.5, 0.25, yellow);
        }
        "PT" => {
            p.rect_filled(*rect, 0.0, red);
            vstripe(p, rect, 0.4, 0.0, green);
            disc(p, egui::Pos2::new(rect.left() + rect.width() * 0.4, cx.y), rect.height() * 0.2, yellow);
        }
        "SE" => {
            p.rect_filled(*rect, 0.0, Color32::from_rgb(40, 90, 160));
            p.line_segment(
                [egui::Pos2::new(rect.left() + rect.width() * 0.36, rect.top()), egui::Pos2::new(rect.left() + rect.width() * 0.36, rect.bottom())],
                egui::Stroke::new(rect.height() * 0.2, yellow),
            );
            p.line_segment(
                [egui::Pos2::new(rect.left(), rect.center().y), egui::Pos2::new(rect.right(), rect.center().y)],
                egui::Stroke::new(rect.height() * 0.2, yellow),
            );
        }
        "NO" => {
            p.rect_filled(*rect, 0.0, red);
            p.line_segment(
                [egui::Pos2::new(rect.left() + rect.width() * 0.36, rect.top()), egui::Pos2::new(rect.left() + rect.width() * 0.36, rect.bottom())],
                egui::Stroke::new(rect.height() * 0.26, white),
            );
            p.line_segment(
                [egui::Pos2::new(rect.left(), rect.center().y), egui::Pos2::new(rect.right(), rect.center().y)],
                egui::Stroke::new(rect.height() * 0.26, white),
            );
            p.line_segment(
                [egui::Pos2::new(rect.left() + rect.width() * 0.36, rect.top()), egui::Pos2::new(rect.left() + rect.width() * 0.36, rect.bottom())],
                egui::Stroke::new(rect.height() * 0.13, blue),
            );
            p.line_segment(
                [egui::Pos2::new(rect.left(), rect.center().y), egui::Pos2::new(rect.right(), rect.center().y)],
                egui::Stroke::new(rect.height() * 0.13, blue),
            );
        }
        "FI" => {
            p.rect_filled(*rect, 0.0, white);
            p.line_segment(
                [egui::Pos2::new(rect.left() + rect.width() * 0.36, rect.top()), egui::Pos2::new(rect.left() + rect.width() * 0.36, rect.bottom())],
                egui::Stroke::new(rect.height() * 0.28, blue),
            );
            p.line_segment(
                [egui::Pos2::new(rect.left(), rect.center().y), egui::Pos2::new(rect.right(), rect.center().y)],
                egui::Stroke::new(rect.height() * 0.28, blue),
            );
        }
        "DK" => {
            p.rect_filled(*rect, 0.0, red);
            p.line_segment(
                [egui::Pos2::new(rect.left() + rect.width() * 0.36, rect.top()), egui::Pos2::new(rect.left() + rect.width() * 0.36, rect.bottom())],
                egui::Stroke::new(rect.height() * 0.24, white),
            );
            p.line_segment(
                [egui::Pos2::new(rect.left(), rect.center().y), egui::Pos2::new(rect.right(), rect.center().y)],
                egui::Stroke::new(rect.height() * 0.24, white),
            );
        }
        "GR" => {
            p.rect_filled(*rect, 0.0, white);
            let sh = rect.height() / 5.0;
            let mut i = 0;
            while i < 5 {
                p.rect_filled(
                    egui::Rect::from_min_size(
                        egui::Pos2::new(rect.left(), rect.top() + i as f32 * sh),
                        egui::vec2(rect.width(), (sh / 2.0).ceil().max(1.0)),
                    ),
                    0.0,
                    blue,
                );
                i += 2;
            }
            p.rect_filled(
                egui::Rect::from_min_size(rect.left_top(), egui::vec2(rect.width() * 0.36, rect.height() * 0.6)),
                0.0,
                blue,
            );
        }
        "BE" => {
            p.rect_filled(*rect, 0.0, dark);
            vstripe(p, rect, 1.0 / 3.0, 1.0 / 3.0, yellow);
            vstripe(p, rect, 1.0 / 3.0, 2.0 / 3.0, red);
        }
        "SG" | "ID" => {
            p.rect_filled(*rect, 0.0, red);
            hstripe(p, rect, 0.5, 0.5, white);
            if code == "SG" {
                disc(
                    p,
                    egui::Pos2::new(rect.left() + rect.width() * 0.24, rect.top() + rect.height() * 0.25),
                    rect.height() * 0.14,
                    white,
                );
            }
        }
        "KR" => {
            p.rect_filled(*rect, 0.0, white);
            disc(p, cx, rect.height() * 0.26, red);
            p.rect_filled(
                egui::Rect::from_min_max(
                    egui::Pos2::new(cx.x - rect.height() * 0.26, cx.y),
                    egui::Pos2::new(cx.x + rect.height() * 0.26, cx.y + rect.height() * 0.26),
                ),
                0.0,
                blue,
            );
        }
        "AU" | "NZ" => {
            p.rect_filled(*rect, 0.0, blue);
            let cw = rect.width() * 0.45;
            let ch = rect.height() * 0.5;
            p.rect_filled(egui::Rect::from_min_size(rect.left_top(), egui::vec2(cw, ch)), 0.0, red);
            disc(p, egui::Pos2::new(rect.left() + rect.width() * 0.75, rect.top() + rect.height() * 0.32), rect.height() * 0.08, white);
            disc(p, egui::Pos2::new(rect.left() + rect.width() * 0.72, rect.top() + rect.height() * 0.70), rect.height() * 0.08, white);
        }
        "BR" => {
            p.rect_filled(*rect, 0.0, green);
            disc(p, cx, rect.height() * 0.34, yellow);
            disc(p, cx, rect.height() * 0.2, blue);
        }
        "MY" => {
            p.rect_filled(*rect, 0.0, white);
            hstripe(p, rect, 0.25, 0.0, red);
            hstripe(p, rect, 0.25, 0.5, red);
            p.rect_filled(
                egui::Rect::from_min_size(rect.left_top(), egui::vec2(rect.width() * 0.45, rect.height() * 0.55)),
                0.0,
                blue,
            );
            disc(p, egui::Pos2::new(rect.left() + rect.width() * 0.22, rect.top() + rect.height() * 0.28), rect.height() * 0.14, yellow);
        }
        "AE" => {
            p.rect_filled(*rect, 0.0, green);
            hstripe(p, rect, 1.0 / 3.0, 1.0 / 3.0, white);
            hstripe(p, rect, 1.0 / 3.0, 2.0 / 3.0, dark);
            vstripe(p, rect, 0.26, 0.0, red);
        }
        "HK" => {
            p.rect_filled(*rect, 0.0, Color32::from_rgb(212, 42, 42));
            disc(p, cx, rect.height() * 0.22, white);
        }
        "PK" => {
            p.rect_filled(*rect, 0.0, Color32::from_rgb(22, 112, 62));
            vstripe(p, rect, 0.26, 0.0, white);
            disc(p, egui::Pos2::new(rect.left() + rect.width() * 0.62, cx.y), rect.height() * 0.22, white);
            disc(p, egui::Pos2::new(rect.left() + rect.width() * 0.67, cx.y - rect.height() * 0.04), rect.height() * 0.18, Color32::from_rgb(22, 112, 62));
        }
        "CH" => {
            p.rect_filled(*rect, 0.0, red);
            p.line_segment(
                [egui::Pos2::new(cx.x, rect.top() + rect.height() * 0.2), egui::Pos2::new(cx.x, rect.bottom() - rect.height() * 0.2)],
                egui::Stroke::new(rect.height() * 0.2, white),
            );
            p.line_segment(
                [egui::Pos2::new(cx.x - rect.height() * 0.3, cx.y), egui::Pos2::new(cx.x + rect.height() * 0.3, cx.y)],
                egui::Stroke::new(rect.height() * 0.2, white),
            );
        }
        "CZ" => {
            p.rect_filled(*rect, 0.0, white);
            hstripe(p, rect, 0.5, 0.5, red);
            vstripe(p, rect, 0.34, 0.0, blue);
        }
        "TW" => {
            p.rect_filled(*rect, 0.0, red);
            p.rect_filled(
                egui::Rect::from_min_size(rect.left_top(), egui::vec2(rect.width() * 0.45, rect.height() * 0.5)),
                0.0,
                blue,
            );
            disc(p, egui::Pos2::new(rect.left() + rect.width() * 0.22, rect.top() + rect.height() * 0.25), rect.height() * 0.12, white);
        }
        "IL" => {
            p.rect_filled(*rect, 0.0, white);
            hstripe(p, rect, 0.18, 0.1, blue);
            hstripe(p, rect, 0.18, 0.72, blue);
            disc(p, cx, rect.height() * 0.14, blue);
        }
        "MX" => {
            p.rect_filled(*rect, 0.0, green);
            vstripe(p, rect, 1.0 / 3.0, 1.0 / 3.0, white);
            vstripe(p, rect, 1.0 / 3.0, 2.0 / 3.0, red);
            disc(p, cx, rect.height() * 0.12, Color32::from_rgb(138, 96, 52));
        }
        "ZA" => {
            p.rect_filled(*rect, 0.0, red);
            hstripe(p, rect, 0.5, 0.5, blue);
            hstripe(p, rect, 0.26, 0.37, green);
            vstripe(p, rect, 0.22, 0.0, dark);
        }
        "TH" => {
            p.rect_filled(*rect, 0.0, red);
            hstripe(p, rect, 0.66, 0.17, white);
            hstripe(p, rect, 0.34, 0.33, blue);
        }
        "VN" => {
            p.rect_filled(*rect, 0.0, Color32::from_rgb(218, 37, 29));
            disc(p, cx, rect.height() * 0.2, yellow);
        }
        "SA" => {
            p.rect_filled(*rect, 0.0, Color32::from_rgb(22, 128, 66));
            p.line_segment(
                [egui::Pos2::new(rect.left() + rect.width() * 0.24, cx.y), egui::Pos2::new(rect.right() - rect.width() * 0.24, cx.y)],
                egui::Stroke::new(rect.height() * 0.14, white),
            );
        }
        "AR" => {
            let sky = Color32::from_rgb(116, 172, 223);
            p.rect_filled(*rect, 0.0, sky);
            hstripe(p, rect, 1.0 / 3.0, 1.0 / 3.0, white);
            disc(p, cx, rect.height() * 0.12, yellow);
        }
        "CL" => {
            p.rect_filled(*rect, 0.0, white);
            hstripe(p, rect, 0.5, 0.5, red);
            p.rect_filled(
                egui::Rect::from_min_size(rect.left_top(), egui::vec2(rect.width() * 0.38, rect.height() * 0.5)),
                0.0,
                blue,
            );
        }
        "SK" | "SI" | "HR" => {
            p.rect_filled(*rect, 0.0, white);
            hstripe(p, rect, 1.0 / 3.0, 1.0 / 3.0, blue);
            hstripe(p, rect, 1.0 / 3.0, 2.0 / 3.0, red);
            disc(p, egui::Pos2::new(rect.left() + rect.width() * 0.32, cx.y), rect.height() * 0.14, red);
        }
        "CA" => {
            p.rect_filled(*rect, 0.0, white);
            vstripe(p, rect, 0.25, 0.0, red);
            vstripe(p, rect, 0.25, 0.75, red);
            let m = egui::Pos2::new(rect.center().x, rect.center().y);
            p.line_segment(
                [egui::Pos2::new(m.x, m.y - rect.height() * 0.22), egui::Pos2::new(m.x, m.y + rect.height() * 0.22)],
                egui::Stroke::new(rect.width() * 0.06, red),
            );
        }
        _ => {}
    }
}

/// Aggregate a grouped time series into `(name, in_bytes, out_bytes)` totals so
/// Traffic Type and Countries keep their exact Upload/Download bar split.
fn group_totals(g: &GroupData) -> Vec<(String, f64, f64)> {
    let mut map: HashMap<i64, (f64, f64)> = HashMap::new();
    for (_ts, id, i, o) in &g.rows {
        let e = map.entry(*id).or_insert((0.0, 0.0));
        e.0 += *i;
        e.1 += *o;
    }
    map.into_iter()
        .map(|(id, (i, o))| {
            let name = g
                .names
                .get(&id)
                .cloned()
                .unwrap_or_else(|| format!("#{}", id));
            (name, i, o)
        })
        .collect()
}

/// Allocate a 16x11 flag rect (only when the code is supported) and draw it.
/// Returns false when nothing was drawn.
fn flag_ui(ui: &mut egui::Ui, code: &str) -> bool {
    if !flag_known(code) {
        return false;
    }
    let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 11.0), egui::Sense::hover());
    draw_flag(ui.painter(), &rect, code);
    true
}

fn group_series(g: &GroupData) -> Vec<Series> {
    let first = g.rows.first().map(|r| r.0).unwrap_or(g.from);
    let mut x0 = ((g.from.max(first - 60.0)) / 60.0).ceil() * 60.0;
    if g.to <= x0 {
        x0 = (g.from / 60.0).ceil() * 60.0;
    }
    let n = (((g.to - x0) / 60.0).floor() as usize + 1).min(25000);
    if n == 0 {
        return Vec::new();
    }
    let mut totals: HashMap<i64, f64> = HashMap::new();
    for (_, key, i, o) in &g.rows {
        *totals.entry(*key).or_default() += i + o;
    }
    let mut order: Vec<(i64, f64)> = totals.into_iter().collect();
    order.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut per_key: HashMap<i64, Vec<f64>> = HashMap::new();
    for (ts, key, i, o) in &g.rows {
        let idx = ((ts - x0) / 60.0).round() as usize;
        if idx < n {
            let v = per_key.entry(*key).or_insert_with(|| vec![0.0; n]);
            v[idx] += i + o;
        }
    }
    let mut series = Vec::new();
    for (si, (key, _)) in order.iter().take(TOP_N).enumerate() {
        let name = g.names.get(key).cloned().unwrap_or_else(|| format!("?{}", key));
        let empty = vec![0.0; n];
        let vals = per_key.get(key).unwrap_or(&empty);
        series.push(Series {
            name,
            color: series_color(si),
            points: (0..n).map(|i| [x0 + i as f64 * 60.0, vals[i]]).collect(),
        });
    }
    series
}

struct PacketlyApp {
    tab: Tab,
    sel: RangeSel,
    cal_view: (i32, u32),
    cal_anchor: Option<i64>,
    show_custom: bool,
    period: UsagePeriod,
    zoom: f32,
    theme_kind: ThemeKind,
    speed_unit: SpeedUnit,
    graph_mode: GraphMode,
    snap: Arc<Mutex<Arc<Snapshot>>>,
    tx: std::sync::mpsc::Sender<UiMsg>,
    cache: Mutex<ChartCache>,
    icon_tex: HashMap<i64, egui::TextureHandle>,
    icon_tex_hash: HashMap<i64, u64>,
    quota_app: String,
    quota_period: String,
    quota_value: String,
    quota_unit: i64,
    quota_err: Option<String>,
    auto_scale: bool,
    scale_cap: f64,
    data_scale_cap: f64,
    show_scale: bool,
    sel_drag: Option<(f64, f64)>,
    sel_drag_start_px: Option<f32>,
    traffic_sort: SortKey,
    traffic_filter: String,
    usage_sort: SortKey,
    usage_filter: String,
    alert_filter: AlertFilter,
    alert_range: AlertRange,
    alert_search: String,
    alert_filter_open: bool,
    alert_range_open: bool,
    alert_expanded: Option<i64>,
    sel_sort: SortKey,
    detail_tab: usize,
    detail_sort: SortKey,
    settings_open: bool,
    start_minimized: bool,
    flags: Arc<Mutex<UiFlags>>,
    // Smooth VSync viewport scroll & scale animation state
    anim_x1: f64,
    base_x0: f64,
    base_x1: f64,
    anim_y_top: f64,
    anim_k: f64,
    anim_last: Option<std::time::Instant>,
    anim_sel_key: String,
    clock_unix0: f64,
    clock_inst0: std::time::Instant,
    scrub_lo: f64,
    scrub_hi: f64,
    scrub_drag: ScrubDrag,
    export_note: Option<(String, std::time::Instant)>,
}

#[derive(Clone)]
enum UiMsg {
    Refresh(Tab, RangeSel, UsagePeriod),
    Selection(Option<(f64, f64)>),
    ScrubRange(Option<(f64, f64)>),
    AppDetail(Option<(i64, i64, i64)>),
    SetQuota {
        app_id: Option<i64>,
        period: String,
        limit_bytes: i64,
    },
    DeleteQuota {
        app_id: Option<i64>,
        period: String,
    },
    MarkAlertsSeen,
    SetAppMuted(i64, bool),
}

impl PacketlyApp {
    fn is_scrub_zoomed(&self) -> bool {
        self.scrub_lo > 0.001 || self.scrub_hi < 0.999
    }

    fn theme(&self) -> Theme {
        Theme::for_kind(self.theme_kind)
    }

    fn apply_visuals(ctx: &egui::Context, t: &Theme) {
        let dark = t.text.r() > 128;
        let mut vis = if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        vis.dark_mode = dark;
        vis.panel_fill = t.bg;
        vis.window_fill = t.card;
        vis.extreme_bg_color = t.card2;
        vis.override_text_color = Some(t.text);
        vis.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, t.text);
        vis.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, t.border);
        vis.widgets.noninteractive.bg_fill = t.card2;
        vis.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, t.text);
        vis.widgets.inactive.bg_fill = t.card;
        vis.widgets.inactive.weak_bg_fill = t.card;
        vis.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, t.border);
        vis.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, t.text);
        vis.widgets.hovered.bg_fill = t.card2;
        vis.widgets.hovered.weak_bg_fill = t.card2;
        vis.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, t.text);
        vis.widgets.active.bg_fill = t.card2;
        vis.widgets.active.weak_bg_fill = t.card2;
        vis.widgets.open.fg_stroke = egui::Stroke::new(1.0_f32, t.text);
        vis.widgets.open.bg_fill = t.card2;
        vis.widgets.open.weak_bg_fill = t.card2;
        vis.selection.stroke = egui::Stroke::new(1.0_f32, t.accent);
        ctx.set_visuals(vis);
    }

    fn save_prefs(&self) {
        let _ = std::fs::write(
            prefs_file(),
            format!(
                "dark={}\nzoom={}\nautoscale={}\nscalecap={}\ndatacap={}\nstartmin={}\ntheme={}\nspeedunit={}\ngraphmode={}",
                self.theme_kind != ThemeKind::Light,
                self.zoom,
                self.auto_scale as i32,
                self.scale_cap,
                self.data_scale_cap,
                self.start_minimized as i32,
                self.theme_kind.pref_str(),
                self.speed_unit.pref_str(),
                self.graph_mode.pref_str(),
            ),
        );
    }

    /// Identifies domain-grouped / background / unresolved process entries
    /// (never treated as normal apps with missing .exe icons).
    fn is_pseudo_app(name: &str) -> bool {
        let s = name.trim();
        s.starts_with("unknown:")
            || s.starts_with("unidentified:")
            || s.ends_with(" (System)")
            || s == "Background Traffic"
    }

    /// Resolves an app's icon into one of three distinct visuals:
    ///   - Real extracted Windows .exe texture
    ///   - Unidentified / system / domain-grouped process badge (violet network constellation)
    ///   - Real app without an embedded icon (sky-blue application window tile)
    fn resolve_app_icon(&mut self, ctx: &egui::Context, id: i64, name: &str) -> AppIconKind {
        if Self::is_pseudo_app(name) {
            return AppIconKind::Unidentified;
        }
        if let Some(tex) = self.icon_texture(ctx, id) {
            return AppIconKind::Texture(tex);
        }
        AppIconKind::MissingExe
    }

    fn icon_texture(&mut self, ctx: &egui::Context, id: i64) -> Option<egui::TextureHandle> {
        let snap = self.snap.lock().unwrap().clone();
        if let Some(bytes) = snap.icons.get(&id) {
            if !bytes.is_empty() {
                let h = fnv1a64(bytes);
                if self.icon_tex_hash.get(&id) == Some(&h) {
                    if let Some(tex) = self.icon_tex.get(&id) {
                        return Some(tex.clone());
                    }
                }
                if let Ok(img) = image::load_from_memory(bytes) {
                    let rgba = img.to_rgba8();
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, &rgba.into_raw());
                    let tex = ctx.load_texture(
                        format!("icon-{}-{:x}", id, h),
                        color_img,
                        egui::TextureOptions::LINEAR,
                    );
                    self.icon_tex.insert(id, tex.clone());
                    self.icon_tex_hash.insert(id, h);
                    return Some(tex);
                }
            }
        }
        self.icon_tex.get(&id).cloned()
    }

    fn nav(&mut self, ctx: &egui::Context) {
        let t = self.theme();
        let (unseen, selection_paused, conn_err) = {
            let snap = self.snap.lock().unwrap();
            (
                snap.unseen,
                self.tab == Tab::Graph && snap.sel.is_some(),
                snap.error.clone(),
            )
        };
        egui::TopBottomPanel::top("nav")
            .frame(egui::Frame::none().fill(t.nav_bg).inner_margin(egui::Margin::symmetric(16.0, 8.0)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Packetly").size(17.0).strong().color(t.text));
                    ui.add_space(30.0);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        for tab in [Tab::Graph, Tab::Traffic, Tab::Usage, Tab::Alerts] {
                            let mut label = tab.label().to_string();
                            if tab == Tab::Alerts && unseen > 0 {
                                label = format!("{} ({})", label, unseen);
                            }
                            if ui
                                .selectable_label(self.tab == tab, egui::RichText::new(label).strong())
                                .clicked()
                            {
                                self.tab = tab;
                                self.show_custom = false;
                                self.show_scale = false;
                                let _ = self.tx.send(UiMsg::Refresh(self.tab, self.sel.clone(), self.period));
                            }
                            ui.add_space(14.0);
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if selection_paused {
                            ui.colored_label(
                                egui::Color32::from_rgb(240, 200, 60),
                                egui::RichText::new("⏸ paused").size(12.0),
                            );
                            ui.add_space(10.0);
                        }
                        if ui
                            .button(if self.settings_open { "✕ close" } else { "⚙ settings" })
                            .clicked()
                        {
                            self.settings_open = !self.settings_open;
                        }
                        if conn_err.is_some() {
                            ui.add_space(8.0);
                            ui.colored_label(
                                t.danger,
                                egui::RichText::new("⚠ Collector offline — retrying").size(11.5),
                            );
                        }
                        ui.add_space(8.0);

                    });
                });
            });
    }

    fn range_bar(&mut self, ctx: &egui::Context) {
        let t = self.theme();
        let on_usage = self.tab == Tab::Usage;
        let custom_active = if on_usage {
            self.period == UsagePeriod::Custom
        } else {
            matches!(self.sel, RangeSel::Custom(_, _))
        };
        egui::TopBottomPanel::top("rangebar")
            .frame(egui::Frame::none().fill(t.bg).inner_margin(egui::Margin::symmetric(16.0, 2.0)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if self.tab == Tab::Traffic {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.traffic_filter)
                                .hint_text("Filter apps, hosts, types, countries…")
                                .desired_width(230.0),
                        );
                        if !self.traffic_filter.is_empty() && ui.small_button("✕").clicked() {
                            self.traffic_filter.clear();
                        }
                        ui.add_space(6.0);
                        ui.menu_button("Export ▾", |ui| {
                            if ui.button("Export CSV…").clicked() {
                                let snap = self.snap.lock().unwrap().clone();
                                let csv = export_traffic_csv(&self.sel.label(), &snap.apps, &snap.hosts);
                                let msg = match write_export_to_downloads("traffic", "csv", &csv) {
                                    Ok(f) => format!("Saved Downloads\\{}", f),
                                    Err(e) => format!("Export failed: {}", e),
                                };
                                self.export_note = Some((msg, std::time::Instant::now()));
                                ui.close_menu();
                            }
                            if ui.button("Export JSON…").clicked() {
                                let snap = self.snap.lock().unwrap().clone();
                                let json = export_traffic_json(&self.sel.label(), &snap.apps, &snap.hosts);
                                let msg = match write_export_to_downloads("traffic", "json", &json) {
                                    Ok(f) => format!("Saved Downloads\\{}", f),
                                    Err(e) => format!("Export failed: {}", e),
                                };
                                self.export_note = Some((msg, std::time::Instant::now()));
                                ui.close_menu();
                            }
                        });
                    } else if self.tab == Tab::Usage {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.usage_filter)
                                .hint_text("Filter applications…")
                                .desired_width(230.0),
                        );
                        if !self.usage_filter.is_empty() && ui.small_button("✕").clicked() {
                            self.usage_filter.clear();
                        }
                        ui.add_space(6.0);
                        ui.menu_button("Export ▾", |ui| {
                            if ui.button("Export CSV…").clicked() {
                                let snap = self.snap.lock().unwrap().clone();
                                let csv = export_usage_csv(self.period.label(), &snap.usage_per_app);
                                let msg = match write_export_to_downloads("usage", "csv", &csv) {
                                    Ok(f) => format!("Saved Downloads\\{}", f),
                                    Err(e) => format!("Export failed: {}", e),
                                };
                                self.export_note = Some((msg, std::time::Instant::now()));
                                ui.close_menu();
                            }
                            if ui.button("Export JSON…").clicked() {
                                let snap = self.snap.lock().unwrap().clone();
                                let json = export_usage_json(
                                    self.period.label(),
                                    &snap.usage_per_app,
                                    snap.usage_total,
                                );
                                let msg = match write_export_to_downloads("usage", "json", &json) {
                                    Ok(f) => format!("Saved Downloads\\{}", f),
                                    Err(e) => format!("Export failed: {}", e),
                                };
                                self.export_note = Some((msg, std::time::Instant::now()));
                                ui.close_menu();
                            }
                        });
                    } else {
                        ui.weak("Filter");
                    }
                    if let Some((ref note, at)) = self.export_note {
                        if at.elapsed() < Duration::from_secs(5) {
                            ui.add_space(6.0);
                            ui.weak(egui::RichText::new(note).size(11.0).color(t.accent));
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let custom_resp = ui.selectable_label(custom_active, "Custom…");
                        let mut just_toggled_custom = false;
                        if custom_resp.clicked() {
                            just_toggled_custom = true;
                            if on_usage {
                                self.period = UsagePeriod::Custom;
                            }
                            self.show_custom = !self.show_custom;
                            if self.show_custom {
                                self.cal_anchor = None;
                                let base = match &self.sel {
                                    RangeSel::Custom(_, t) => *t,
                                    _ => chrono::Local::now().timestamp(),
                                };
                                use chrono::{Datelike, TimeZone};
                                let dt = chrono::Local
                                    .timestamp_opt(base, 0)
                                    .single()
                                    .unwrap_or_default();
                                self.cal_view = (dt.year(), dt.month());
                            }
                            let _ = self.tx.send(UiMsg::Refresh(
                                self.tab,
                                self.sel.clone(),
                                self.period,
                            ));
                        }
                        if self.show_custom {
                            let rect = custom_resp.rect;
                            let area_resp = egui::Area::new(egui::Id::new("custom-calendar"))
                                .order(egui::Order::Foreground)
                                .fixed_pos(egui::Pos2::new(
                                    (rect.right() - 276.0).max(8.0),
                                    rect.bottom() + 6.0,
                                ))
                                .show(ctx, |ui| {
                                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                                        ui.set_min_width(264.0);
                                        calendar_body(ui, self);
                                    });
                                });
                            if !just_toggled_custom {
                                let clicked_out = ctx.input(|i| i.pointer.primary_pressed())
                                    && ctx
                                        .input(|i| i.pointer.interact_pos())
                                        .map(|p| {
                                            !area_resp.response.rect.contains(p)
                                                && !custom_resp.rect.contains(p)
                                        })
                                        .unwrap_or(false);
                                if clicked_out {
                                    self.show_custom = false;
                                }
                            }
                        }
                        ui.add_space(6.0);
                        if on_usage {
                            egui::ComboBox::from_id_source("range_usage")
                                .selected_text(self.period.label())
                                .show_ui(ui, |ui| {
                                    for pk in UsagePeriod::all() {
                                        if ui.selectable_label(self.period == pk, pk.label()).clicked() {
                                            self.period = pk;
                                            if pk == UsagePeriod::Custom
                                                && !matches!(self.sel, RangeSel::Custom(_, _))
                                            {
                                                self.show_custom = true;
                                                self.cal_anchor = None;
                                                use chrono::Datelike;
                                                let dt = chrono::Local::now();
                                                self.cal_view = (dt.year(), dt.month());
                                            } else {
                                                self.show_custom = false;
                                            }
                                            let _ = self.tx.send(UiMsg::Refresh(
                                                self.tab,
                                                self.sel.clone(),
                                                self.period,
                                            ));
                                        }
                                    }
                                });
                        } else {
                            egui::ComboBox::from_id_source("range")
                                .selected_text(self.sel.label())
                                .show_ui(ui, |ui| {
                                    for r in Range::all() {
                                        let is_sel = matches!(&self.sel, RangeSel::Preset(p) if *p == r);
                                        if ui.selectable_label(is_sel, r.label()).clicked() {
                                            self.sel = RangeSel::Preset(r);
                                            self.show_custom = false;
                                            self.scrub_lo = 0.0;
                                            self.scrub_hi = 1.0;
                                            self.scrub_drag = ScrubDrag::None;
                                            let _ = self.tx.send(UiMsg::Refresh(
                                                self.tab,
                                                self.sel.clone(),
                                                self.period,
                                            ));
                                        }
                                    }
                                });
                        }
                    });
                });

            });
    }

    fn summary_bar(&mut self, ctx: &egui::Context) {
        let t = self.theme();
        let dark_theme = t.text.r() > 128;
        egui::TopBottomPanel::bottom("summary")
            .frame(egui::Frame::none().fill(t.card).inner_margin(egui::Margin::symmetric(16.0, 8.0)))
            .show(ctx, |ui| {
                let snap = self.snap.lock().unwrap().clone();
                let sel_active = self.tab == Tab::Graph && snap.sel.is_some();
                let scrub_zoomed = self.tab == Tab::Graph && self.is_scrub_zoomed();

                let mut base_in = snap.lanwan.lan_in + snap.lanwan.wan_in;
                let mut base_out = snap.lanwan.lan_out + snap.lanwan.wan_out;
                let mut base_lanwan = snap.lanwan;
                let base_span = snap
                    .traffic
                    .as_ref()
                    .map(|tr| (tr.to - tr.from).max(1.0))
                    .unwrap_or(1.0);

                // Determine full overview domain [mx0, mx1] & cached mini curves
                let mut mx0 = snap.traffic.as_ref().map(|tr| tr.from).unwrap_or(0.0);
                let mut mx1 = snap.traffic.as_ref().map(|tr| tr.to).unwrap_or(0.0);
                let mini_series_opt = snap.traffic.as_ref().map(|traffic| {
                    let ver = traffic_ver(traffic);
                    let mut cache = self.cache.lock().unwrap();
                    let stale = cache
                        .mini
                        .as_ref()
                        .map_or(true, |(v, th, _)| *v != ver || *th != self.theme_kind);
                    if stale {
                        let p = pivot(traffic, t.in_c, t.out_c);
                        let mr = if p.bucket <= 1.5 { 2usize } else { 1usize };
                        let mut curves: Vec<Vec<[f64; 2]>> = p
                            .series
                            .iter()
                            .map(|s| {
                                let pass1 = moving_avg(&s.points, mr);
                                let pass2 = moving_avg(&pass1, 1);
                                let pass3 = moving_avg(&pass2, 1);
                                smooth(&pass3, 420)
                            })
                            .collect();
                        let mut m_max = 0.0_f64;
                        for pts in &curves {
                            for pt in pts {
                                m_max = m_max.max(pt[1]);
                            }
                        }
                        if m_max > 0.0 && p.y_max > 0.0 {
                            let mk = p.y_max / m_max;
                            for pts in &mut curves {
                                for pt in pts.iter_mut() {
                                    pt[1] *= mk;
                                }
                            }
                        }
                        cache.mini = Some((ver, self.theme_kind, Arc::new(curves)));
                    }
                    cache.mini.as_ref().unwrap().2.clone()
                });
                if self.base_x1 > self.base_x0 {
                    mx0 = self.base_x0;
                    mx1 = self.base_x1;
                } else if let Some(ref mini_series) = mini_series_opt {
                    for pts in mini_series.iter() {
                        if let (Some(a), Some(b)) = (pts.first(), pts.last()) {
                            mx0 = mx0.min(a[0]);
                            mx1 = mx1.max(b[0]);
                        }
                    }
                }
                let full_span = (mx1 - mx0).max(1.0);
                let zoom_t0 = mx0 + self.scrub_lo * full_span;
                let zoom_t1 = mx0 + self.scrub_hi * full_span;

                let (span_secs, total_in, total_out, lanwan, in_rate_text, out_rate_text) =
                    if let Some(sd) = snap.sel.as_ref().filter(|_| self.tab == Tab::Graph) {
                        let sp = (sd.t1 - sd.t0).max(1.0);
                        (
                            sp,
                            sd.total_in,
                            sd.total_out,
                            sd.lanwan,
                            fmt_rate_unit(sd.total_in, sp, self.speed_unit),
                            fmt_rate_unit(sd.total_out, sp, self.speed_unit),
                        )
                    } else if scrub_zoomed {
                        if let Some(ref tr) = snap.traffic {
                            let mut zi = 0.0_f64;
                            let mut zo = 0.0_f64;
                            for r in &tr.rows {
                                if r.0 >= zoom_t0 && r.0 <= zoom_t1 {
                                    zi += r.2;
                                    zo += r.3;
                                }
                            }
                            base_in = zi;
                            base_out = zo;
                            if let Some(slw) = snap.scrub_lanwan {
                                base_lanwan = slw;
                            } else {
                                let wtot = (snap.lanwan.wan_in + snap.lanwan.wan_out)
                                    + (snap.lanwan.lan_in + snap.lanwan.lan_out);
                                if wtot > 0.0 {
                                    let scale = ((zi + zo) / wtot).clamp(0.0, 1.0);
                                    base_lanwan = LanWan {
                                        lan_in: snap.lanwan.lan_in * scale,
                                        lan_out: snap.lanwan.lan_out * scale,
                                        wan_in: snap.lanwan.wan_in * scale,
                                        wan_out: snap.lanwan.wan_out * scale,
                                        live_in_bps: 0.0,
                                        live_out_bps: 0.0,
                                    };
                                }
                            }
                        }
                        let sp = (zoom_t1 - zoom_t0).max(1.0);
                        (
                            sp,
                            base_in,
                            base_out,
                            base_lanwan,
                            fmt_rate_unit(base_in, sp, self.speed_unit),
                            fmt_rate_unit(base_out, sp, self.speed_unit),
                        )
                    } else {
                        (
                            base_span,
                            base_in,
                            base_out,
                            base_lanwan,
                            fmt_speed(snap.lanwan.live_in_bps, self.speed_unit),
                            fmt_speed(snap.lanwan.live_out_bps, self.speed_unit),
                        )
                    };
                let _ = span_secs;

                let full_w = ui.available_width().max(240.0);

                // ---- ROW 1: Download stats | ↓ | Semicircle Arc Gauge (bell+ & total) | ↑ | Upload stats | Divider | WAN & LAN split bars ----
                let (r1, _) = ui.allocate_exact_size(egui::vec2(full_w, 62.0), egui::Sense::hover());
                let p = ui.painter();

                let val_w = 78.0_f32;
                let arrow_w = 18.0_f32;
                let arc_box_w = 90.0_f32;
                let x_down = r1.left();
                let x_arr_d = x_down + val_w + 4.0;
                let x_arc = x_arr_d + arrow_w + 6.0;
                let x_arr_u = x_arc + arc_box_w + 6.0;
                let x_up = x_arr_u + arrow_w + 4.0;
                let x_div = x_up + val_w + 18.0;
                let cy_row = r1.center().y;

                // Download value (right-aligned) + live/slice rate
                p.text(
                    egui::Pos2::new(x_down + val_w, cy_row - 8.0),
                    egui::Align2::RIGHT_CENTER,
                    fmt_b(total_in),
                    egui::FontId::proportional(14.5),
                    t.text,
                );
                p.text(
                    egui::Pos2::new(x_down + val_w, cy_row + 10.0),
                    egui::Align2::RIGHT_CENTER,
                    &in_rate_text,
                    egui::FontId::proportional(11.0),
                    t.dim,
                );
                if sel_active || scrub_zoomed {
                    p.text(
                        egui::Pos2::new(x_down, cy_row - 19.0),
                        egui::Align2::LEFT_CENTER,
                        if sel_active { "Selected" } else { "Zoomed" },
                        egui::FontId::proportional(9.5),
                        egui::Color32::from_rgb(110, 205, 165),
                    );
                }

                // Crisp painted download arrow ↓
                draw_arrow_v(p, egui::Pos2::new(x_arr_d + arrow_w * 0.5, cy_row), true, t.in_c);

                // Center 180-degree semicircle arc gauge (flat open bottom from -PI to 0)
                let arc_rect = egui::Rect::from_min_size(
                    egui::Pos2::new(x_arc, r1.top()),
                    egui::vec2(arc_box_w, r1.height()),
                );
                let arc_cx = arc_rect.center().x;
                let arc_cy = arc_rect.bottom() - 8.0;
                let arc_r = 35.0_f32;
                let arc_stroke_w = 4.2_f32;
                let grand_io = total_in + total_out;
                let total_lbl = fmt_b(grand_io);
                let arc_layout = compute_arc_label_layout(arc_r, arc_stroke_w, &total_lbl);
                let segs = 40usize;
                if grand_io > 0.0 {
                    let frac = (total_in / grand_io).clamp(0.0, 1.0) as f32;
                    let mut left_pts = Vec::new();
                    let mut right_pts = Vec::new();
                    for i in 0..=segs {
                        let f = i as f32 / segs as f32;
                        let a = -std::f32::consts::PI + std::f32::consts::PI * f;
                        let pt = egui::Pos2::new(arc_cx + arc_r * a.cos(), arc_cy + arc_r * a.sin());
                        if f <= frac {
                            left_pts.push(pt);
                        }
                        if f >= frac {
                            right_pts.push(pt);
                        }
                    }
                    if left_pts.len() >= 2 {
                        p.add(egui::Shape::line(left_pts, egui::Stroke::new(arc_stroke_w, t.in_c)));
                    }
                    if right_pts.len() >= 2 {
                        p.add(egui::Shape::line(right_pts, egui::Stroke::new(arc_stroke_w, t.out_c)));
                    }
                } else {
                    let mut track = Vec::with_capacity(segs + 1);
                    for i in 0..=segs {
                        let a = -std::f32::consts::PI + std::f32::consts::PI * (i as f32 / segs as f32);
                        track.push(egui::Pos2::new(arc_cx + arc_r * a.cos(), arc_cy + arc_r * a.sin()));
                    }
                    p.add(egui::Shape::line(track, egui::Stroke::new(arc_stroke_w, t.card2)));
                }

                // Bell+ icon inside semicircle (click jumps to Alerts) + bold combined total below it
                let bell_center = egui::Pos2::new(arc_cx, arc_cy + arc_layout.bell_offset_y);
                let bell_hit = egui::Rect::from_center_size(bell_center, egui::vec2(22.0, 18.0));
                let bell_resp = ui.interact(
                    bell_hit,
                    egui::Id::new("summary-bell-btn"),
                    egui::Sense::click(),
                );
                let bell_col = if snap.unseen > 0 || bell_resp.hovered() {
                    egui::Color32::from_rgb(232, 148, 58)
                } else {
                    t.dim
                };
                draw_bell_plus_icon(p, bell_center, bell_col);
                if bell_resp.clicked() {
                    self.tab = Tab::Alerts;
                    let _ = self.tx.send(UiMsg::Refresh(self.tab, self.sel.clone(), self.period));
                }
                let unread_tip = if snap.unseen > 0 {
                    format!("{} unread alerts — click to view", snap.unseen)
                } else {
                    "View Alerts".to_string()
                };
                bell_resp.on_hover_text(unread_tip);

                let mut total_galley = p.layout_no_wrap(
                    total_lbl.clone(),
                    egui::FontId::proportional(arc_layout.font_size),
                    t.text,
                );
                if total_galley.size().x > arc_layout.max_text_w && total_galley.size().x > 0.0 {
                    let shrunk = (arc_layout.font_size * (arc_layout.max_text_w / total_galley.size().x) * 0.96_f32).max(8.0_f32);
                    total_galley = p.layout_no_wrap(total_lbl, egui::FontId::proportional(shrunk), t.text);
                }
                let total_pos = egui::Pos2::new(
                    arc_cx - total_galley.size().x * 0.5,
                    arc_cy + arc_layout.total_offset_y - total_galley.size().y * 0.5,
                );
                p.galley(total_pos, total_galley, t.text);

                // Crisp painted upload arrow ↑
                draw_arrow_v(p, egui::Pos2::new(x_arr_u + arrow_w * 0.5, cy_row), false, t.out_c);

                // Upload value (left-aligned) + live/slice rate
                p.text(
                    egui::Pos2::new(x_up, cy_row - 8.0),
                    egui::Align2::LEFT_CENTER,
                    fmt_b(total_out),
                    egui::FontId::proportional(14.5),
                    t.text,
                );
                p.text(
                    egui::Pos2::new(x_up, cy_row + 10.0),
                    egui::Align2::LEFT_CENTER,
                    &out_rate_text,
                    egui::FontId::proportional(11.0),
                    t.dim,
                );

                // Vertical divider between totals and WAN/LAN
                p.line_segment(
                    [
                        egui::Pos2::new(x_div, r1.top() + 8.0),
                        egui::Pos2::new(x_div, r1.bottom() - 8.0),
                    ],
                    egui::Stroke::new(1.0_f32, t.border),
                );

                // Right WAN & LAN stacked rows with dual-color proportional split bars
                let wl_left = x_div + 18.0;
                let wl_right = r1.right() - 2.0;
                if wl_right > wl_left + 120.0 {
                    let lbl_w = 32.0_f32;
                    let num_w = 72.0_f32;
                    let bar_left = wl_left + lbl_w + num_w + 14.0;
                    let bar_avail = (wl_right - bar_left).max(16.0);
                    let wan_tot = lanwan.wan_in + lanwan.wan_out;
                    let lan_tot = lanwan.lan_in + lanwan.lan_out;
                    let max_wl = wan_tot.max(lan_tot).max(1.0);
                    let row_ys = [cy_row - 9.0, cy_row + 10.0];

                    for (idx, (label, row_in, row_out)) in [
                        ("WAN", lanwan.wan_in, lanwan.wan_out),
                        ("LAN", lanwan.lan_in, lanwan.lan_out),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let ry = row_ys[idx];
                        let row_tot = row_in + row_out;
                        p.text(
                            egui::Pos2::new(wl_left, ry),
                            egui::Align2::LEFT_CENTER,
                            label,
                            egui::FontId::proportional(11.5),
                            t.dim,
                        );
                        p.text(
                            egui::Pos2::new(wl_left + lbl_w + num_w, ry),
                            egui::Align2::RIGHT_CENTER,
                            fmt_b(row_tot),
                            egui::FontId::proportional(12.5),
                            t.text,
                        );
                        if row_tot > 0.0 {
                            let fill_w = ((row_tot / max_wl) as f32 * bar_avail).max(6.0);
                            let in_share = (row_in / row_tot).clamp(0.0, 1.0) as f32;
                            let in_w = (fill_w * in_share).round();
                            let out_w = (fill_w - in_w).max(0.0);
                            let bar_top = ry - 2.5;
                            let bar_h = 5.0_f32;

                            if in_w >= 1.0 && out_w >= 1.0 {
                                p.rect_filled(
                                    egui::Rect::from_min_size(
                                        egui::Pos2::new(bar_left, bar_top),
                                        egui::vec2(in_w + 2.0, bar_h),
                                    ),
                                    2.5_f32,
                                    t.in_c,
                                );
                                p.rect_filled(
                                    egui::Rect::from_min_size(
                                        egui::Pos2::new(bar_left + in_w, bar_top),
                                        egui::vec2(out_w, bar_h),
                                    ),
                                    2.5_f32,
                                    t.out_c,
                                );
                            } else {
                                let single_col = if in_w >= out_w { t.in_c } else { t.out_c };
                                p.rect_filled(
                                    egui::Rect::from_min_size(
                                        egui::Pos2::new(bar_left, bar_top),
                                        egui::vec2(fill_w, bar_h),
                                    ),
                                    2.5_f32,
                                    single_col,
                                );
                            }
                        }
                    }
                }

                ui.add_space(6.0);

                // ---- ROW 2: Full-width overview minimap (curves + alert pins + inline time ticks) & interactive scrubber rail ----
                let mheight = 54.0_f32;
                let rail_h = 18.0_f32;
                let (scrub_rect, scrub_resp) = ui.allocate_exact_size(
                    egui::vec2(full_w, mheight + rail_h),
                    egui::Sense::click_and_drag(),
                );
                let mrect = egui::Rect::from_min_size(
                    scrub_rect.min,
                    egui::vec2(scrub_rect.width(), mheight),
                );
                let mpainter = ui.painter_at(mrect);
                let mini_bg = if dark_theme {
                    srgb_alpha(t.plot_bg, 0.92)
                } else {
                    t.plot_bg
                };
                mpainter.rect_filled(mrect, 3.0_f32, mini_bg);
                mpainter.rect_stroke(mrect, 3.0_f32, egui::Stroke::new(1.0_f32, t.border));

                let ticks_band_h = 16.0_f32;
                let mtop = mrect.top() + 4.0;
                let mbase = mrect.bottom() - ticks_band_h - 1.0;
                let mh = (mbase - mtop).max(1.0);
                let mw = mrect.width().max(1.0);

                mpainter.line_segment(
                    [
                        egui::Pos2::new(mrect.left(), mbase),
                        egui::Pos2::new(mrect.right(), mbase),
                    ],
                    egui::Stroke::new(1.0_f32, srgb_alpha(t.border, 0.65)),
                );

                if let Some(ref mini_series) = mini_series_opt {
                    if mx1 > mx0 {
                        let mspan_x = (mx1 - mx0).max(1e-6);
                        let mut my_max = 1.0_f64;
                        let clipped_mini: Vec<Vec<[f64; 2]>> = mini_series
                            .iter()
                            .map(|pts| {
                                let cpts = clip_and_scale(pts, mx0, mx1, 1.0, f64::INFINITY);
                                for pt in &cpts {
                                    my_max = my_max.max(pt[1]);
                                }
                                cpts
                            })
                            .collect();
                        let my_top = if self.anim_y_top > 0.0 {
                            self.anim_y_top.max(1024.0)
                        } else {
                            my_max * 1.12
                        };
                        let mini_colors = [t.out_c, t.in_c];
                        let (ma_top, ma_bot) = if dark_theme { (0.30, 0.06) } else { (0.38, 0.12) };
                        let mini_screen: Vec<Vec<egui::Pos2>> = clipped_mini
                            .iter()
                            .map(|pts| {
                                pts.iter()
                                    .map(|pt| {
                                        let x = project_mini_x(pt[0], mx0, mx1, mrect.left(), mw);
                                        let y = mbase - (((pt[1].min(my_top)) / my_top) as f32) * mh;
                                        egui::Pos2::new(x, y)
                                    })
                                    .collect()
                            })
                            .collect();
                        for (idx, spts) in mini_screen.iter().enumerate() {
                            let c = mini_colors[idx % mini_colors.len()];
                            paint_gradient_fill(&mpainter, spts, c, mtop, mbase, ma_top, ma_bot);
                        }
                        for (idx, spts) in mini_screen.iter().enumerate() {
                            if spts.len() >= 2 {
                                let c = mini_colors[idx % mini_colors.len()];
                                mpainter.add(egui::Shape::line(
                                    spts.clone(),
                                    egui::Stroke::new(1.1_f32, c),
                                ));
                            }
                        }

                        // Inline time ticks tucked cleanly along the bottom strip inside the minimap
                        let step = self.sel.x_step(mspan_x);
                        let amode = axis_mode_for(&self.sel, mspan_x);
                        let ticks = time_ticks(mx0, mx1, step);
                        let mut last_lbl_x = f32::NEG_INFINITY;
                        for ts in ticks {
                            let tx = project_mini_x(ts, mx0, mx1, mrect.left(), mw);
                            if tx - last_lbl_x >= 56.0 && tx > mrect.left() + 24.0 && tx < mrect.right() - 24.0 {
                                mpainter.line_segment(
                                    [
                                        egui::Pos2::new(tx, mbase),
                                        egui::Pos2::new(tx, mbase + 3.0),
                                    ],
                                    egui::Stroke::new(1.0_f32, srgb_alpha(t.border, 0.9)),
                                );
                                mpainter.text(
                                    egui::Pos2::new(tx, mrect.bottom() - 6.5),
                                    egui::Align2::CENTER_CENTER,
                                    fmt_time_axis(ts, amode),
                                    egui::FontId::proportional(9.5),
                                    t.dim,
                                );
                                last_lbl_x = tx;
                            }
                        }

                        // Orange alert pins plotted onto the minimap timeline
                        let hover_pos = ctx.input(|i| i.pointer.hover_pos());
                        let mut hovered_pin_tip: Option<String> = None;
                        let pin_col = egui::Color32::from_rgb(232, 148, 58);
                        let pin_rim = egui::Color32::from_rgb(255, 206, 130);
                        for ev in &snap.events {
                            if alert_is_log(ev) || ev.ts < mx0 || ev.ts > mx1 {
                                continue;
                            }
                            let px = project_mini_x(ev.ts, mx0, mx1, mrect.left(), mw);
                            let py = (mbase - 11.0).max(mtop + 5.0);
                            mpainter.line_segment(
                                [egui::Pos2::new(px, py + 2.5), egui::Pos2::new(px, mbase - 1.0)],
                                egui::Stroke::new(1.0_f32, srgb_alpha(pin_col, 0.75)),
                            );
                            mpainter.circle_filled(egui::Pos2::new(px, py), 3.0_f32, pin_col);
                            mpainter.circle_filled(egui::Pos2::new(px - 0.8, py - 0.8), 1.0_f32, pin_rim);
                            if let Some(hp) = hover_pos {
                                if hp.distance(egui::Pos2::new(px, py)) <= 8.0 {
                                    let pa = parse_alert(ev);
                                    let msg: String = pa.segments.iter().map(|(s, _)| s.as_str()).collect();
                                    hovered_pin_tip = Some(format!(
                                        "{}\n{}",
                                        fmt_time_tooltip(ev.ts),
                                        msg
                                    ));
                                }
                            }
                        }
                        if let Some(tip) = hovered_pin_tip {
                            egui::show_tooltip_text(
                                ctx,
                                ui.layer_id(),
                                egui::Id::new("minimap-pin-tip"),
                                tip,
                            );
                        }
                    }
                }

                // Dimmed outer overlays + crisp boundary vertical hairlines
                let x_lo = scrub_rect.left() + (self.scrub_lo as f32) * mw;
                let x_hi = scrub_rect.left() + (self.scrub_hi as f32) * mw;
                let mask_col = if dark_theme {
                    egui::Color32::from_rgba_unmultiplied(8, 10, 18, 128)
                } else {
                    egui::Color32::from_rgba_unmultiplied(20, 28, 44, 56)
                };
                if x_lo > mrect.left() + 1.0 {
                    mpainter.rect_filled(
                        egui::Rect::from_min_max(mrect.min, egui::Pos2::new(x_lo, mrect.bottom())),
                        0.0_f32,
                        mask_col,
                    );
                }
                if x_hi < mrect.right() - 1.0 {
                    mpainter.rect_filled(
                        egui::Rect::from_min_max(egui::Pos2::new(x_hi, mrect.top()), mrect.max),
                        0.0_f32,
                        mask_col,
                    );
                }
                if scrub_zoomed || self.scrub_drag != ScrubDrag::None {
                    let edge_col = srgb_alpha(t.accent, 0.85);
                    mpainter.line_segment(
                        [egui::Pos2::new(x_lo, mrect.top()), egui::Pos2::new(x_lo, mrect.bottom())],
                        egui::Stroke::new(1.2_f32, edge_col),
                    );
                    mpainter.line_segment(
                        [egui::Pos2::new(x_hi, mrect.top()), egui::Pos2::new(x_hi, mrect.bottom())],
                        egui::Stroke::new(1.2_f32, edge_col),
                    );
                }

                // Bottom scrubber rail + left/right circular draggable thumb handles
                let rail_y = mrect.bottom() + rail_h * 0.52;
                let rp = ui.painter_at(scrub_rect.expand(8.0));
                rp.line_segment(
                    [
                        egui::Pos2::new(scrub_rect.left(), rail_y),
                        egui::Pos2::new(scrub_rect.right(), rail_y),
                    ],
                    egui::Stroke::new(2.0_f32, srgb_alpha(t.border, 0.9)),
                );
                rp.line_segment(
                    [
                        egui::Pos2::new(x_lo, rail_y),
                        egui::Pos2::new(x_hi, rail_y),
                    ],
                    egui::Stroke::new(2.0_f32, if scrub_zoomed { t.accent } else { srgb_alpha(t.dim, 0.65) }),
                );
                let handle_fill = if dark_theme {
                    egui::Color32::from_rgb(138, 146, 162)
                } else {
                    t.card
                };
                for hx in [x_lo, x_hi] {
                    rp.circle_filled(egui::Pos2::new(hx, rail_y), 5.5_f32, handle_fill);
                    rp.circle_stroke(
                        egui::Pos2::new(hx, rail_y),
                        5.5_f32,
                        egui::Stroke::new(1.4_f32, if scrub_zoomed { t.accent } else { t.dim }),
                    );
                }

                // Scrubber pointer interactions (handle drag, middle pan, double-click reset)
                if self.tab == Tab::Graph {
                    if scrub_resp.double_clicked() {
                        self.scrub_lo = 0.0;
                        self.scrub_hi = 1.0;
                        self.scrub_drag = ScrubDrag::None;
                        let _ = self.tx.send(UiMsg::ScrubRange(None));
                    }
                    if scrub_resp.drag_started() {
                        if let Some(pos) = scrub_resp.interact_pointer_pos() {
                            let frac = ((pos.x - scrub_rect.left()) / mw) as f64;
                            if (pos.x - x_lo).abs() <= 12.0 {
                                self.scrub_drag = ScrubDrag::Left;
                            } else if (pos.x - x_hi).abs() <= 12.0 {
                                self.scrub_drag = ScrubDrag::Right;
                            } else if scrub_zoomed && pos.x > x_lo && pos.x < x_hi {
                                self.scrub_drag = ScrubDrag::Pan {
                                    anchor_frac: frac.clamp(0.0, 1.0),
                                    orig_lo: self.scrub_lo,
                                    orig_hi: self.scrub_hi,
                                };
                            }
                        }
                    }
                    if scrub_resp.dragged() && self.scrub_drag != ScrubDrag::None {
                        if let Some(pos) = scrub_resp.interact_pointer_pos() {
                            let frac = ((pos.x - scrub_rect.left()) / mw) as f64;
                            let (nlo, nhi) = apply_scrub_drag(self.scrub_lo, self.scrub_hi, self.scrub_drag, frac);
                            self.scrub_lo = nlo;
                            self.scrub_hi = nhi;
                        }
                    }
                    if scrub_resp.drag_stopped() && self.scrub_drag != ScrubDrag::None {
                        self.scrub_drag = ScrubDrag::None;
                        if self.is_scrub_zoomed() {
                            let z0 = mx0 + self.scrub_lo * full_span;
                            let z1 = mx0 + self.scrub_hi * full_span;
                            let _ = self.tx.send(UiMsg::ScrubRange(Some((z0, z1))));
                        } else {
                            let _ = self.tx.send(UiMsg::ScrubRange(None));
                        }
                    }
                }
            });
}

    fn graph_tab(&mut self, ctx: &egui::Context) {
        let t = self.theme();
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(t.bg).inner_margin(egui::Margin::symmetric(16.0, 4.0)))
            .show(ctx, |ui| {
                let snap = self.snap.lock().unwrap().clone();

                let ver = snap.traffic.as_ref().map(traffic_ver);
                {
                    let mut cache = self.cache.lock().unwrap();
                    if ver != Some(cache.version) || cache.theme != self.theme_kind {
                        if let Some(tr) = &snap.traffic {
                            let p = pivot(tr, t.in_c, t.out_c);
                            cache.version = ver.unwrap_or(0);
                            cache.theme = self.theme_kind;
                            cache.pivot = if p.series.is_empty() { None } else { Some(Arc::new(p)) };
                            cache.rendered = None;
                        }
                    }
                }
                let p = self.cache.lock().unwrap().pivot.clone();

                ui.horizontal(|ui| {
                    let lbl = if self.auto_scale {
                        "Auto-scale".to_string()
                    } else if self.graph_mode == GraphMode::Data {
                        format!("cap {}", fmt_volume_compact(self.data_scale_cap))
                    } else {
                        format!("cap {}", fmt_speed_compact(self.scale_cap, self.speed_unit))
                    };
                    let resp = ui.button(format!("{lbl} ▾"));
                    let mut just_toggled_scale = false;
                    if resp.clicked() {
                        just_toggled_scale = true;
                        self.show_scale = !self.show_scale;
                    }
                    if self.show_scale {
                        let area_resp = egui::Area::new(egui::Id::new("scale-menu"))
                            .order(egui::Order::Foreground)
                            .fixed_pos(egui::Pos2::new(
                                resp.rect.left(),
                                resp.rect.bottom() + 4.0,
                            ))
                            .show(ctx, |ui| {
                                egui::Frame::popup(ui.style()).show(ui, |ui| {
                                    ui.set_min_width(200.0);
                                    if ui
                                        .checkbox(&mut self.auto_scale, "Auto-Scale")
                                        .changed()
                                    {
                                        self.save_prefs();
                                    }
                                    ui.weak(
                                        egui::RichText::new(
                                            "Uncheck Auto-Scale to set the desired graph scale manually.",
                                        )
                                        .size(10.5),
                                    );
                                    if !self.auto_scale {
                                        ui.separator();
                                        egui::ScrollArea::vertical()
                                            .max_height(240.0)
                                            .show(ui, |ui| {
                                                if self.graph_mode == GraphMode::Data {
                                                    for val in [
                                                        10_000_000.0_f64,
                                                        25_000_000.0,
                                                        50_000_000.0,
                                                        100_000_000.0,
                                                        200_000_000.0,
                                                        500_000_000.0,
                                                        1_000_000_000.0,
                                                        2_000_000_000.0,
                                                        5_000_000_000.0,
                                                        10_000_000_000.0,
                                                        25_000_000_000.0,
                                                        50_000_000_000.0,
                                                        100_000_000_000.0,
                                                    ] {
                                                        if ui
                                                            .selectable_label(
                                                                (self.data_scale_cap - val).abs() < 1.0,
                                                                fmt_volume_compact(val),
                                                            )
                                                            .clicked()
                                                        {
                                                            self.data_scale_cap = val;
                                                            self.show_scale = false;
                                                            self.save_prefs();
                                                        }
                                                    }
                                                } else {
                                                    for val in [
                                                        50_000.0_f64,
                                                        100_000.0,
                                                        250_000.0,
                                                        500_000.0,
                                                        1_000_000.0,
                                                        2_000_000.0,
                                                        5_000_000.0,
                                                        10_000_000.0,
                                                        25_000_000.0,
                                                        50_000_000.0,
                                                        100_000_000.0,
                                                        250_000_000.0,
                                                        500_000_000.0,
                                                        1_000_000_000.0,
                                                        2_000_000_000.0,
                                                        5_000_000_000.0,
                                                    ] {
                                                        if ui
                                                            .selectable_label(
                                                                (self.scale_cap - val).abs() < 1.0,
                                                                fmt_speed_compact(val, self.speed_unit),
                                                            )
                                                            .clicked()
                                                        {
                                                            self.scale_cap = val;
                                                            self.show_scale = false;
                                                            self.save_prefs();
                                                        }
                                                    }
                                                }
                                            });
                                    }
                                });
                            });
                        if !just_toggled_scale {
                            let clicked_out = ctx.input(|i| i.pointer.primary_pressed())
                                && ctx
                                    .input(|i| i.pointer.interact_pos())
                                    .map(|pt| {
                                        !area_resp.response.rect.contains(pt)
                                            && !resp.rect.contains(pt)
                                    })
                                    .unwrap_or(false);
                            if clicked_out {
                                self.show_scale = false;
                            }
                        }
                    }

                    // Compact [ Speed | Data ] segmented toggle beside Auto-scale
                    ui.add_space(6.0);
                    let dark_t = t.text.r() > 128;
                    let seg_bg = if dark_t {
                        srgb_alpha(t.text, 0.06)
                    } else {
                        t.card2
                    };
                    let seg_active = srgb_alpha(t.in_c, if dark_t { 0.28 } else { 0.16 });
                    let seg_stroke = srgb_alpha(t.in_c, 0.55);
                    egui::Frame::none()
                        .fill(seg_bg)
                        .rounding(6.0_f32)
                        .stroke(egui::Stroke::new(1.0_f32, t.border))
                        .inner_margin(egui::Margin::symmetric(2.0, 2.0))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for mode in [GraphMode::Speed, GraphMode::Data] {
                                let active = self.graph_mode == mode;
                                let g = ui.painter().layout_no_wrap(
                                    mode.label().to_string(),
                                    egui::FontId::proportional(11.0),
                                    if active { t.text } else { t.dim },
                                );
                                let (pr, presp_m) = ui.allocate_exact_size(
                                    egui::vec2(g.size().x + 14.0, 19.0),
                                    egui::Sense::click(),
                                );
                                if presp_m.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if active {
                                    ui.painter().rect_filled(pr, 4.5_f32, seg_active);
                                    ui.painter().rect_stroke(
                                        pr,
                                        4.5_f32,
                                        egui::Stroke::new(1.0_f32, seg_stroke),
                                    );
                                } else if presp_m.hovered() {
                                    ui.painter().rect_filled(
                                        pr,
                                        4.5_f32,
                                        srgb_alpha(t.text, 0.06),
                                    );
                                }
                                ui.painter().galley(
                                    egui::Pos2::new(
                                        pr.center().x - g.size().x * 0.5,
                                        pr.center().y - g.size().y * 0.5,
                                    ),
                                    g,
                                    t.text,
                                );
                                if presp_m.clicked() && self.graph_mode != mode {
                                    self.graph_mode = mode;
                                    self.save_prefs();
                                }
                                presp_m.on_hover_text(match mode {
                                    GraphMode::Speed => "Live throughput speed (MB/s or Mbps)",
                                    GraphMode::Data => "Cumulative Download + Upload total across this window",
                                });
                            }
                        });
                });

                egui::Frame::none()
                    .fill(t.plot_bg)
                    .rounding(8.0)
                    .inner_margin(egui::Margin {
                        left: 2.0,
                        right: 2.0,
                        top: 10.0,
                        bottom: 24.0,
                    })
                    .show(ui, |ui| {
                        match (&snap.traffic, &p) {
                            (Some(_), Some(p)) if !p.series.is_empty() => {
                                let axis_mode = axis_mode_for(&self.sel, p.x1 - p.x0);
                                let x_step = self.sel.x_step(p.x1 - p.x0);
                                let cap = if self.auto_scale {
                                    f64::INFINITY
                                } else {
                                    self.scale_cap
                                };
                                // Crisp 3-pass box smoothing + Catmull-Rom over ~180–340
                                // display buckets: preserves sculpted organic shoulders,
                                // double-peaks, deep valleys, and balanced upload/download
                                // volume while normalizing peak height to the exact raw
                                // display-bucket peak on the Y-axis.
                                let r = if p.bucket <= 1.5 { 2usize } else { 1usize };
                                let (rendered, _target_k) = {
                                    let mut cache = self.cache.lock().unwrap();
                                    let stale = cache.rendered.as_ref().map_or(true, |rd| {
                                        rd.ver != ver.unwrap_or(0) || rd.r != r
                                    });
                                    if stale {
                                        let series_pts: Vec<Vec<[f64; 2]>> = p
                                            .series
                                            .iter()
                                            .map(|s| {
                                                let pass1 = moving_avg(&s.points, r);
                                                let pass2 = moving_avg(&pass1, 1);
                                                let pass3 = moving_avg(&pass2, 1);
                                                smooth(&pass3, 1400)
                                            })
                                            .collect();
                                        let tail_cut = if p.bucket <= 1.5 && p.n > 6 {
                                            p.x1 - 2.0
                                        } else {
                                            f64::INFINITY
                                        };
                                        let mut rendered_max = 0.0_f64;
                                        for pts in &series_pts {
                                            for pt in pts {
                                                if pt[0] <= tail_cut {
                                                    rendered_max = rendered_max.max(pt[1]);
                                                }
                                            }
                                        }
                                        let tk = if rendered_max > 0.0 && p.y_max > 0.0 {
                                            p.y_max / rendered_max
                                        } else {
                                            1.0
                                        };
                                        cache.rendered = Some(Rendered {
                                            ver: ver.unwrap_or(0),
                                            r,
                                            target_k: tk,
                                            series: Arc::new(series_pts),
                                        });
                                    }
                                    let rd = cache.rendered.as_ref().unwrap();
                                    (rd.series.clone(), rd.target_k)
                                };

                                // Scale from the RAW bucket peak (p.y_max, normalized to bytes/sec)
                                // using 4 clean single-unit ticks in the active SpeedUnit.
                                let target_y_top = if self.auto_scale {
                                    compute_y_axis_top(p.y_max, self.speed_unit, 4)
                                } else {
                                    self.scale_cap
                                };

                                // Reuse frame-locked VSync continuous viewport glide from advance_live_anim
                                let base_x1 = if self.base_x1 > self.base_x0 {
                                    self.base_x1
                                } else {
                                    p.x1
                                };
                                let base_x0 = if self.base_x1 > self.base_x0 {
                                    self.base_x0
                                } else {
                                    p.x0
                                };
                                let base_span = (base_x1 - base_x0).max(p.bucket);
                                let (view_x0, view_x1) = if self.is_scrub_zoomed()
                                    || self.scrub_drag != ScrubDrag::None
                                {
                                    let lo = self.scrub_lo.clamp(0.0, 0.98);
                                    let hi = self.scrub_hi.clamp((lo + 0.02).min(1.0), 1.0);
                                    (base_x0 + lo * base_span, base_x0 + hi * base_span)
                                } else {
                                    (base_x0, base_x1)
                                };
                                let is_data_mode = self.graph_mode == GraphMode::Data;
                                let (cum_dn_pts, cum_tot_pts, cum_peak) = if is_data_mode
                                    && p.series.len() >= 2
                                {
                                    let (raw_dn, raw_tot, pk) = build_cumulative_series(
                                        &p.series[1].points,
                                        &p.series[0].points,
                                        p.bucket,
                                        view_x0,
                                        view_x1,
                                    );
                                    let data_cap = if self.auto_scale {
                                        f64::INFINITY
                                    } else {
                                        self.data_scale_cap
                                    };
                                    let sm_dn: Vec<[f64; 2]> = smooth_monotonic(&raw_dn, 1200)
                                        .into_iter()
                                        .map(|pt| [pt[0], pt[1].min(data_cap)])
                                        .collect();
                                    let sm_tot: Vec<[f64; 2]> = smooth_monotonic(&raw_tot, 1200)
                                        .into_iter()
                                        .enumerate()
                                        .map(|(i, pt)| {
                                            let lo = sm_dn.get(i).map(|d| d[1]).unwrap_or(0.0);
                                            [pt[0], pt[1].min(data_cap).max(lo)]
                                        })
                                        .collect();
                                    (sm_dn, sm_tot, pk)
                                } else {
                                    (Vec::new(), Vec::new(), 0.0)
                                };

                                let (y_top, y_ticks) = if is_data_mode {
                                    let dt = if self.auto_scale {
                                        compute_y_axis_volume_top(cum_peak, 4)
                                    } else {
                                        self.data_scale_cap.max(1000.0)
                                    };
                                    (dt, compute_y_axis_volume_ticks(dt, 4))
                                } else {
                                    let st = self.anim_y_top.max(1000.0);
                                    (st, compute_y_axis_ticks(target_y_top, self.speed_unit, 4))
                                };
                                let cur_k = self.anim_k;

                                let visible_series: Vec<Vec<[f64; 2]>> = if is_data_mode {
                                    Vec::new()
                                } else {
                                    rendered
                                        .iter()
                                        .map(|pts| clip_and_scale(pts, view_x0, view_x1, cur_k, cap))
                                        .collect()
                                };

                                let plot = Plot::new("traffic")
                                    .x_axis_formatter(|_, _| String::new())
                                    .y_axis_formatter(|_, _| String::new())
                                    .label_formatter(|_, _| String::new())
                                    .allow_drag(false)
                                    .allow_zoom(false)
                                    .allow_scroll(false)
                                    .show_grid(egui::Vec2b::FALSE)
                                    .show_background(false)
                                    .set_margin_fraction(egui::Vec2::ZERO)
                                    .show_axes([false, false])
                                    .height((ui.available_height() * 0.88).max(280.0))
                                    .include_x(view_x0)
                                    .include_x(view_x1)
                                    .include_y(0.0)
                                    .include_y(y_top * 1.07);
                                let dark_theme = t.text.r() > 128;
                                let presp = plot.show(ui, |_plot_ui| {});

                                {
                                    let rect = *presp.transform.frame();
                                    let clip_plot = egui::Rect::from_min_max(
                                        egui::Pos2::new(rect.left(), rect.top() - 4.0),
                                        egui::Pos2::new(rect.right(), rect.bottom() + 2.0),
                                    );
                                    let label_rect = egui::Rect::from_min_max(
                                        egui::Pos2::new(rect.left(), rect.top() - 4.0),
                                        egui::Pos2::new(rect.right(), rect.bottom() + 24.0),
                                    );
                                    let painter = ui.painter_at(clip_plot);
                                    let label_painter = ui.painter_at(label_rect);

                                    // Layer 1: Subtle vertical + horizontal gridlines BEHIND curves
                                    let vgrid = match self.theme_kind {
                                        ThemeKind::Light => srgb_alpha(egui::Color32::from_rgb(15, 23, 42), 0.05),
                                        ThemeKind::Elite => srgb_alpha(egui::Color32::WHITE, 0.025),
                                        _ => srgb_alpha(egui::Color32::WHITE, 0.032),
                                    };
                                    let x_ticks = time_ticks(view_x0, view_x1, x_step);
                                    for &ts in &x_ticks {
                                        let px = presp.transform.position_from_point_x(ts);
                                        painter.line_segment(
                                            [
                                                egui::Pos2::new(px, rect.top()),
                                                egui::Pos2::new(px, rect.bottom()),
                                            ],
                                            egui::Stroke::new(1.0_f32, vgrid),
                                        );
                                    }
                                    let mut y_labels: Vec<(String, f32)> = Vec::new();
                                    for (yv, lbl) in y_ticks {
                                        let py = presp.transform.position_from_point_y(yv);
                                        if py >= rect.top() && py <= rect.bottom() {
                                            painter.line_segment(
                                                [
                                                    egui::Pos2::new(rect.left(), py),
                                                    egui::Pos2::new(rect.right(), py),
                                                ],
                                                egui::Stroke::new(1.0_f32, t.grid),
                                            );
                                            y_labels.push((lbl, py));
                                        }
                                    }

                                    // Layer 2 & 3: Area fills + crisp strokes
                                    let base_y = presp
                                        .transform
                                        .position_from_point_y(0.0)
                                        .min(rect.bottom());
                                    let (a_top, a_bot) =
                                        if dark_theme { (0.38, 0.08) } else { (0.36, 0.10) };

                                    if is_data_mode {
                                        let to_screen = |pts: &[[f64; 2]]| -> Vec<egui::Pos2> {
                                            pts.iter()
                                                .map(|pt| {
                                                    egui::Pos2::new(
                                                        presp
                                                            .transform
                                                            .position_from_point_x(pt[0]),
                                                        presp
                                                            .transform
                                                            .position_from_point_y(pt[1]),
                                                    )
                                                })
                                                .collect()
                                        };
                                        let s_dn = to_screen(&cum_dn_pts);
                                        let s_tot = to_screen(&cum_tot_pts);
                                        paint_gradient_fill(
                                            &painter,
                                            &s_dn,
                                            t.in_c,
                                            rect.top(),
                                            base_y,
                                            a_top,
                                            a_bot,
                                        );
                                        paint_stacked_band_fill(
                                            &painter,
                                            &s_dn,
                                            &s_tot,
                                            t.out_c,
                                            a_top,
                                            a_bot * 1.8,
                                        );
                                        if s_dn.len() >= 2 {
                                            painter.add(egui::Shape::line(
                                                s_dn,
                                                egui::Stroke::new(1.9_f32, t.in_c),
                                            ));
                                        }
                                        if s_tot.len() >= 2 {
                                            painter.add(egui::Shape::line(
                                                s_tot,
                                                egui::Stroke::new(1.9_f32, t.out_c),
                                            ));
                                        }
                                    } else {
                                        let screen_series: Vec<Vec<egui::Pos2>> = visible_series
                                            .iter()
                                            .map(|pts| {
                                                pts.iter()
                                                    .map(|pt| {
                                                        egui::Pos2::new(
                                                            presp
                                                                .transform
                                                                .position_from_point_x(pt[0]),
                                                            presp
                                                                .transform
                                                                .position_from_point_y(pt[1]),
                                                        )
                                                    })
                                                    .collect()
                                            })
                                            .collect();
                                        for (s, spts) in p.series.iter().zip(screen_series.iter()) {
                                            paint_gradient_fill(
                                                &painter,
                                                spts,
                                                s.color,
                                                rect.top(),
                                                base_y,
                                                a_top,
                                                a_bot,
                                            );
                                        }
                                        for (s, spts) in p.series.iter().zip(screen_series.iter()) {
                                            if spts.len() >= 2 {
                                                painter.add(egui::Shape::line(
                                                    spts.clone(),
                                                    egui::Stroke::new(1.9_f32, s.color),
                                                ));
                                            }
                                        }
                                    }

                                    // Layer 4: Axis labels (single-unit /s Y labels without top-border clipping, X cleanly in bottom strip)
                                    for (lbl, py) in y_labels {
                                        let (ly, align) = y_label_pos(py, rect.top());
                                        label_painter.text(
                                            egui::Pos2::new(rect.left() + 6.0, ly),
                                            align,
                                            lbl,
                                            egui::FontId::proportional(11.0),
                                            t.axis,
                                        );
                                    }
                                    for &ts in &x_ticks {
                                        let px = presp.transform.position_from_point_x(ts);
                                        if px > rect.left() + 18.0 && px < rect.right() - 18.0 {
                                            label_painter.text(
                                                egui::Pos2::new(px, rect.bottom() + 17.0),
                                                egui::Align2::CENTER_BOTTOM,
                                                fmt_time_axis(ts, axis_mode),
                                                egui::FontId::proportional(11.0),
                                                t.axis,
                                            );
                                        }
                                    }
                                }

                                // ---- drag selection over the plot ----
                                {
                                    let frame = presp.transform.frame();
                                    let pointer = ctx.pointer_latest_pos();
                                    let pressed = ctx.input(|i| i.pointer.primary_pressed());
                                    let down = ctx.input(|i| i.pointer.primary_down());
                                    let released = ctx.input(|i| i.pointer.primary_released());
                                    // only interact with the plot when the pointer is over
                                    // the PLOT's own layer - clicks on the selection popup /
                                    // details popup / combo menus (which overlap the plot
                                    // rect) must not start or clear a selection
                                    let over_plot = pointer
                                        .map(|pos| {
                                            ctx.layer_id_at(pos).map_or(false, |l| {
                                                l == presp.response.layer_id
                                            })
                                        })
                                        .unwrap_or(false);
                                    if pressed && over_plot {
                                        if let Some(pos) = pointer {
                                            if frame.contains(pos) {
                                                let ts = presp
                                                    .transform
                                                    .value_from_position(pos)
                                                    .x
                                                    .clamp(view_x0, view_x1);
                                                self.sel_drag = Some((ts, ts));
                                                self.sel_drag_start_px = Some(pos.x);
                                            }
                                        }
                                    } else if down && self.sel_drag.is_some() {
                                        if let (Some(pos), Some((s0, _))) =
                                            (pointer, self.sel_drag)
                                        {
                                            let ts = presp
                                                .transform
                                                .value_from_position(pos)
                                                .x
                                                .clamp(view_x0, view_x1);
                                            self.sel_drag = Some((s0, ts));
                                        }
                                    }
                                    if released {
                                        let start_px = self.sel_drag_start_px.take();
                                        if let Some((s0, s1)) = self.sel_drag.take() {
                                            let dragged_px = pointer
                                                .zip(start_px)
                                                .map(|(p, x0)| (p.x - x0).abs())
                                                .unwrap_or(0.0);
                                            if dragged_px >= 6.0 && (s1 - s0).abs() > 0.0 {
                                                let _ = self.tx.send(UiMsg::Selection(Some((
                                                    s0.min(s1),
                                                    s0.max(s1),
                                                ))));
                                            } else {
                                                let _ = self.tx.send(UiMsg::Selection(None));
                                            }
                                        }
                                    }
                                }

                                let band = self
                                    .sel_drag
                                    .map(|(a, b)| (a.min(b), a.max(b)))
                                    .or_else(|| snap.sel.as_ref().map(|s| (s.t0, s.t1)));
                                if let Some((lo, hi)) = band {
                                    let rect = presp.transform.frame();
                                    let painter = ui.painter_at(*rect);
                                    let x0px =
                                        presp.transform.position_from_point_x(lo.min(view_x1));
                                    let x1px =
                                        presp.transform.position_from_point_x(hi.max(view_x0));
                                    let alpha = if t.text.r() > 128 { 38u8 } else { 70u8 };
                                    painter.rect_filled(
                                        egui::Rect::from_min_max(
                                            egui::Pos2::new(x0px, rect.top()),
                                            egui::Pos2::new(x1px, rect.bottom()),
                                        ),
                                        2.0,
                                        egui::Color32::from_rgba_unmultiplied(
                                            110, 205, 165, alpha,
                                        ),
                                    );
                                }

                                if let Some(sd) = &snap.sel {
                                    if self.sel_drag.is_none() {
                                        let mut apps: Vec<SelApp> = sd.apps.clone();
                                        let tie = |a: &SelApp, b: &SelApp| {
                                            a.name
                                                .to_lowercase()
                                                .cmp(&b.name.to_lowercase())
                                                .then_with(|| a.app_id.cmp(&b.app_id))
                                        };
                                        match self.sel_sort {
                                            SortKey::Name => apps.sort_by(tie),
                                            SortKey::Hosts => apps.sort_by(|a, b| {
                                                b.host_count.cmp(&a.host_count).then_with(|| tie(a, b))
                                            }),
                                            SortKey::Down => apps.sort_by(|a, b| {
                                                b.in_bytes
                                                    .partial_cmp(&a.in_bytes)
                                                    .unwrap_or(std::cmp::Ordering::Equal)
                                                    .then_with(|| tie(a, b))
                                            }),
                                            SortKey::Up => apps.sort_by(|a, b| {
                                                b.out_bytes
                                                    .partial_cmp(&a.out_bytes)
                                                    .unwrap_or(std::cmp::Ordering::Equal)
                                                    .then_with(|| tie(a, b))
                                            }),
                                            SortKey::Total => apps.sort_by(|a, b| {
                                                (b.in_bytes + b.out_bytes)
                                                    .partial_cmp(&(a.in_bytes + a.out_bytes))
                                                    .unwrap_or(std::cmp::Ordering::Equal)
                                                    .then_with(|| tie(a, b))
                                            }),
                                        }
                                        let mut sel_peak = 0.0_f64;
                                        for s in &p.series {
                                            for pt in &s.points {
                                                if pt[0] >= sd.t0 - p.bucket * 0.5
                                                    && pt[0] <= sd.t1 + p.bucket * 0.5
                                                {
                                                    sel_peak = sel_peak.max(pt[1]);
                                                }
                                            }
                                        }
                                        let fr = presp.transform.frame();
                                        let sel_x0 = presp.transform.position_from_point_x(
                                            sd.t0.max(view_x0).min(view_x1),
                                        );
                                        let sel_x1 = presp.transform.position_from_point_x(
                                            sd.t1.max(view_x0).min(view_x1),
                                        );
                                        let popup_w = 392.0_f32;
                                        let inner_w = popup_w - 28.0_f32;
                                        let est_h = (156.0_f32
                                            + (apps.len().min(6) as f32) * 32.0_f32
                                            + if sd.hosts.is_empty() {
                                                0.0_f32
                                            } else {
                                                34.0_f32
                                                    + (sd.hosts.len().min(3) as f32) * 24.0_f32
                                            })
                                            .min(410.0_f32);
                                        let pos = compute_sel_popup_pos(
                                            *fr, sel_x0, sel_x1, popup_w, est_h, 80.0_f32,
                                        );
                                        let card_border = if dark_theme {
                                            srgb_alpha(t.text, 0.14)
                                        } else {
                                            t.border
                                        };
                                        let hairline = if dark_theme {
                                            srgb_alpha(t.text, 0.08)
                                        } else {
                                            t.border
                                        };
                                        let row_hover = if dark_theme {
                                            srgb_alpha(t.text, 0.06)
                                        } else {
                                            srgb_alpha(t.accent, 0.08)
                                        };
                                        let pill_bg = if dark_theme {
                                            srgb_alpha(t.text, 0.07)
                                        } else {
                                            t.card2
                                        };
                                        let pill_active_bg = srgb_alpha(
                                            t.accent,
                                            if dark_theme { 0.22 } else { 0.14 },
                                        );
                                        let bar_track = srgb_alpha(t.text, 0.08);
                                        let popup_shadow = egui::epaint::Shadow {
                                            offset: egui::vec2(0.0, 6.0),
                                            blur: 18.0,
                                            spread: 1.0,
                                            color: egui::Color32::from_black_alpha(
                                                if dark_theme { 125 } else { 38 },
                                            ),
                                        };
                                        egui::Area::new(egui::Id::new("sel-popup"))
                                            .order(egui::Order::Foreground)
                                            .fixed_pos(pos)
                                            .show(ctx, |ui| {
                                                egui::Frame::none()
                                                    .fill(t.card)
                                                    .rounding(10.0_f32)
                                                    .stroke(egui::Stroke::new(
                                                        1.0_f32,
                                                        card_border,
                                                    ))
                                                    .shadow(popup_shadow)
                                                    .inner_margin(egui::Margin::symmetric(
                                                        14.0, 12.0,
                                                    ))
                                                    .show(ui, |ui| {
                                                        ui.set_width(inner_w);
                                                        ui.spacing_mut().item_spacing.y = 0.0;

                                                        // ---- 1. Header: compact range + duration pill + subtle close ----
                                                        let (range_lbl, dur_lbl) =
                                                            fmt_selection_header(sd.t0, sd.t1);
                                                        ui.horizontal(|ui| {
                                                            ui.spacing_mut().item_spacing.x = 6.0;
                                                            ui.label(
                                                                egui::RichText::new(&range_lbl)
                                                                    .size(11.0)
                                                                    .color(t.dim),
                                                            );
                                                            egui::Frame::none()
                                                                .fill(pill_bg)
                                                                .rounding(4.0_f32)
                                                                .inner_margin(
                                                                    egui::Margin::symmetric(
                                                                        5.0, 1.5,
                                                                    ),
                                                                )
                                                                .show(ui, |ui| {
                                                                    ui.label(
                                                                        egui::RichText::new(
                                                                            &dur_lbl,
                                                                        )
                                                                        .size(10.0)
                                                                        .color(t.dim),
                                                                    );
                                                                });
                                                            ui.with_layout(
                                                                egui::Layout::right_to_left(
                                                                    egui::Align::Center,
                                                                ),
                                                                |ui| {
                                                                    let (cr, cresp) = ui
                                                                        .allocate_exact_size(
                                                                            egui::vec2(20.0, 20.0),
                                                                            egui::Sense::click(),
                                                                        );
                                                                    if cresp.hovered() {
                                                                        ui.painter().rect_filled(
                                                                            cr,
                                                                            4.0_f32,
                                                                            row_hover,
                                                                        );
                                                                        ui.ctx().set_cursor_icon(
                                                                            egui::CursorIcon::PointingHand,
                                                                        );
                                                                    }
                                                                    ui.painter().text(
                                                                        cr.center(),
                                                                        egui::Align2::CENTER_CENTER,
                                                                        "✕",
                                                                        egui::FontId::proportional(
                                                                            11.0,
                                                                        ),
                                                                        if cresp.hovered() {
                                                                            t.text
                                                                        } else {
                                                                            t.dim
                                                                        },
                                                                    );
                                                                    if cresp.clicked() {
                                                                        let _ = self.tx.send(
                                                                            UiMsg::Selection(None),
                                                                        );
                                                                    }
                                                                },
                                                            );
                                                        });

                                                        // ---- 2. Summary metrics + two-tone proportion bar ----
                                                        ui.add_space(5.0);
                                                        let total_sel =
                                                            (sd.total_in + sd.total_out).max(0.0);
                                                        ui.horizontal(|ui| {
                                                            ui.spacing_mut().item_spacing.x = 8.0;
                                                            ui.strong(
                                                                egui::RichText::new(fmt_b(
                                                                    total_sel,
                                                                ))
                                                                .size(14.5)
                                                                .color(t.text),
                                                            );
                                                            ui.label(
                                                                egui::RichText::new(format!(
                                                                    "↓ {}",
                                                                    fmt_b(sd.total_in)
                                                                ))
                                                                .size(11.5)
                                                                .color(t.in_c),
                                                            );
                                                            ui.label(
                                                                egui::RichText::new(format!(
                                                                    "↑ {}",
                                                                    fmt_b(sd.total_out)
                                                                ))
                                                                .size(11.5)
                                                                .color(t.out_c),
                                                            );
                                                            ui.with_layout(
                                                                egui::Layout::right_to_left(
                                                                    egui::Align::Center,
                                                                ),
                                                                |ui| {
                                                                    ui.label(
                                                                        egui::RichText::new(
                                                                            format!(
                                                                                "Peak {}",
                                                                                fmt_speed(
                                                                                    sel_peak,
                                                                                    self.speed_unit
                                                                                )
                                                                            ),
                                                                        )
                                                                        .size(10.5)
                                                                        .color(t.dim),
                                                                    );
                                                                },
                                                            );
                                                        });

                                                        ui.add_space(6.0);
                                                        let (bar_r, _) = ui.allocate_exact_size(
                                                            egui::vec2(inner_w, 3.5),
                                                            egui::Sense::hover(),
                                                        );
                                                        ui.painter().rect_filled(
                                                            bar_r,
                                                            2.0_f32,
                                                            bar_track,
                                                        );
                                                        if total_sel > 0.0 {
                                                            let in_frac = (sd.total_in / total_sel)
                                                                .clamp(0.0, 1.0)
                                                                as f32;
                                                            let mut in_w = bar_r.width() * in_frac;
                                                            let mut out_w = bar_r.width() - in_w;
                                                            if sd.total_in > 0.0 && in_w < 2.0 {
                                                                in_w = 2.0;
                                                                out_w =
                                                                    (bar_r.width() - in_w).max(0.0);
                                                            }
                                                            if sd.total_out > 0.0 && out_w < 2.0 {
                                                                out_w = 2.0;
                                                                in_w = (bar_r.width() - out_w)
                                                                    .max(0.0);
                                                            }
                                                            if in_w > 0.0 {
                                                                let gap = if out_w > 0.0 {
                                                                    0.75_f32
                                                                } else {
                                                                    0.0_f32
                                                                };
                                                                ui.painter().rect_filled(
                                                                    egui::Rect::from_min_size(
                                                                        bar_r.min,
                                                                        egui::vec2(
                                                                            (in_w - gap).max(1.0),
                                                                            bar_r.height(),
                                                                        ),
                                                                    ),
                                                                    2.0_f32,
                                                                    t.in_c,
                                                                );
                                                            }
                                                            if out_w > 0.0 {
                                                                let gap = if in_w > 0.0 {
                                                                    0.75_f32
                                                                } else {
                                                                    0.0_f32
                                                                };
                                                                ui.painter().rect_filled(
                                                                    egui::Rect::from_min_size(
                                                                        egui::Pos2::new(
                                                                            bar_r.left()
                                                                                + in_w
                                                                                + gap,
                                                                            bar_r.top(),
                                                                        ),
                                                                        egui::vec2(
                                                                            (out_w - gap).max(1.0),
                                                                            bar_r.height(),
                                                                        ),
                                                                    ),
                                                                    2.0_f32,
                                                                    t.out_c,
                                                                );
                                                            }
                                                        }

                                                        // ---- 3. APPLICATIONS header + segmented sort pills ----
                                                        ui.add_space(9.0);
                                                        let (sep1, _) = ui.allocate_exact_size(
                                                            egui::vec2(inner_w, 1.0),
                                                            egui::Sense::hover(),
                                                        );
                                                        ui.painter()
                                                            .rect_filled(sep1, 0.0, hairline);
                                                        ui.add_space(7.0);

                                                        ui.horizontal(|ui| {
                                                            ui.label(
                                                                egui::RichText::new("APPLICATIONS")
                                                                    .size(9.5)
                                                                    .strong()
                                                                    .color(t.dim),
                                                            );
                                                            ui.with_layout(
                                                                egui::Layout::right_to_left(
                                                                    egui::Align::Center,
                                                                ),
                                                                |ui| {
                                                                    ui.spacing_mut()
                                                                        .item_spacing
                                                                        .x = 3.0;
                                                                    for k in SortKey::sel_keys()
                                                                        .into_iter()
                                                                        .rev()
                                                                    {
                                                                        let active =
                                                                            self.sel_sort == k;
                                                                        let lbl = k.short_label();
                                                                        let galley = ui
                                                                            .painter()
                                                                            .layout_no_wrap(
                                                                                lbl.to_string(),
                                                                                egui::FontId::proportional(10.0),
                                                                                if active {
                                                                                    t.text
                                                                                } else {
                                                                                    t.dim
                                                                                },
                                                                            );
                                                                        let sz = egui::vec2(
                                                                            galley.size().x + 10.0,
                                                                            17.0,
                                                                        );
                                                                        let (pr, presp_p) = ui
                                                                            .allocate_exact_size(
                                                                                sz,
                                                                                egui::Sense::click(),
                                                                            );
                                                                        if presp_p.hovered() {
                                                                            ui.ctx().set_cursor_icon(
                                                                                egui::CursorIcon::PointingHand,
                                                                            );
                                                                        }
                                                                        let fill = if active {
                                                                            pill_active_bg
                                                                        } else if presp_p.hovered()
                                                                        {
                                                                            row_hover
                                                                        } else {
                                                                            egui::Color32::TRANSPARENT
                                                                        };
                                                                        if fill
                                                                            != egui::Color32::TRANSPARENT
                                                                        {
                                                                            ui.painter()
                                                                                .rect_filled(
                                                                                    pr, 4.0_f32,
                                                                                    fill,
                                                                                );
                                                                        }
                                                                        if active {
                                                                            ui.painter()
                                                                                .rect_stroke(
                                                                                    pr,
                                                                                    4.0_f32,
                                                                                    egui::Stroke::new(
                                                                                        1.0_f32,
                                                                                        srgb_alpha(
                                                                                            t.accent,
                                                                                            0.45,
                                                                                        ),
                                                                                    ),
                                                                                );
                                                                        }
                                                                        ui.painter().galley(
                                                                            egui::Pos2::new(
                                                                                pr.center().x
                                                                                    - galley
                                                                                        .size()
                                                                                        .x
                                                                                        * 0.5,
                                                                                pr.center().y
                                                                                    - galley
                                                                                        .size()
                                                                                        .y
                                                                                        * 0.5,
                                                                            ),
                                                                            galley,
                                                                            t.text,
                                                                        );
                                                                        if presp_p.clicked() {
                                                                            self.sel_sort = k;
                                                                        }
                                                                    }
                                                                },
                                                            );
                                                        });

                                                        // ---- 4. Interactive app rows with aligned columns + share bars ----
                                                        ui.add_space(5.0);
                                                        let max_app_total = apps
                                                            .iter()
                                                            .map(|a| a.in_bytes + a.out_bytes)
                                                            .fold(0.0_f64, f64::max)
                                                            .max(1.0);
                                                        egui::ScrollArea::vertical()
                                                            .id_salt("sel_apps_scroll")
                                                            .max_height(200.0)
                                                            .show(ui, |ui| {
                                                                ui.spacing_mut().item_spacing.y =
                                                                    2.0;
                                                                let row_w = ui
                                                                    .available_width()
                                                                    .min(inner_w);
                                                                if apps.is_empty() {
                                                                    ui.add_space(4.0);
                                                                    ui.label(
                                                                        egui::RichText::new(
                                                                            "No app traffic in this range",
                                                                        )
                                                                        .size(11.0)
                                                                        .color(t.dim),
                                                                    );
                                                                    ui.add_space(4.0);
                                                                }
                                                                for a in apps.iter().take(20) {
                                                                    let icon = self
                                                                        .resolve_app_icon(
                                                                            ctx, a.app_id, &a.name,
                                                                        );
                                                                    let (rr, rresp) = ui
                                                                        .allocate_exact_size(
                                                                            egui::vec2(row_w, 30.0),
                                                                            egui::Sense::click(),
                                                                        );
                                                                    if rresp.hovered() {
                                                                        ui.painter().rect_filled(
                                                                            rr,
                                                                            5.0_f32,
                                                                            row_hover,
                                                                        );
                                                                        ui.ctx().set_cursor_icon(
                                                                            egui::CursorIcon::PointingHand,
                                                                        );
                                                                    }
                                                                    let painter = ui.painter_at(rr);
                                                                    let top_cy = rr.top() + 11.5;

                                                                    // App icon (16x16)
                                                                    let ir = egui::Rect::from_center_size(
                                                                        egui::Pos2::new(
                                                                            rr.left() + 12.0,
                                                                            top_cy,
                                                                        ),
                                                                        egui::vec2(16.0, 16.0),
                                                                    );
                                                                    paint_resolved_app_icon(
                                                                        &painter, ir, &icon,
                                                                        dark_theme,
                                                                    );

                                                                    // Fixed right-aligned ↑ and ↓ columns
                                                                    let up_g = painter.layout_no_wrap(
                                                                        format!(
                                                                            "↑ {}",
                                                                            fmt_b(a.out_bytes)
                                                                        ),
                                                                        egui::FontId::proportional(
                                                                            11.0,
                                                                        ),
                                                                        t.out_c,
                                                                    );
                                                                    let dn_g = painter.layout_no_wrap(
                                                                        format!(
                                                                            "↓ {}",
                                                                            fmt_b(a.in_bytes)
                                                                        ),
                                                                        egui::FontId::proportional(
                                                                            11.0,
                                                                        ),
                                                                        t.in_c,
                                                                    );
                                                                    let up_right = rr.right() - 6.0;
                                                                    let dn_right = up_right - 76.0;
                                                                    painter.galley(
                                                                        egui::Pos2::new(
                                                                            up_right - up_g.size().x,
                                                                            top_cy
                                                                                - up_g.size().y
                                                                                    * 0.5,
                                                                        ),
                                                                        up_g,
                                                                        t.out_c,
                                                                    );
                                                                    painter.galley(
                                                                        egui::Pos2::new(
                                                                            dn_right - dn_g.size().x,
                                                                            top_cy
                                                                                - dn_g.size().y
                                                                                    * 0.5,
                                                                        ),
                                                                        dn_g,
                                                                        t.in_c,
                                                                    );

                                                                    // Truncated app name + muted host count
                                                                    let name_x = rr.left() + 26.0;
                                                                    let name_right_limit =
                                                                        (dn_right - 82.0)
                                                                            .max(name_x + 48.0);
                                                                    let host_badge = if a.host_count
                                                                        > 0
                                                                    {
                                                                        let txt = if a.host_count
                                                                            == 1
                                                                        {
                                                                            "1 host".to_string()
                                                                        } else {
                                                                            format!(
                                                                                "{} hosts",
                                                                                a.host_count
                                                                            )
                                                                        };
                                                                        Some(
                                                                            painter.layout_no_wrap(
                                                                                txt,
                                                                                egui::FontId::proportional(10.0),
                                                                                t.dim,
                                                                            ),
                                                                        )
                                                                    } else {
                                                                        None
                                                                    };
                                                                    let badge_reserve = host_badge
                                                                        .as_ref()
                                                                        .map(|g| g.size().x + 6.0)
                                                                        .unwrap_or(0.0);
                                                                    let mut name_job =
                                                                        egui::text::LayoutJob::default();
                                                                    name_job.append(
                                                                        &a.name,
                                                                        0.0,
                                                                        egui::TextFormat {
                                                                            font_id: egui::FontId::proportional(12.0),
                                                                            color: t.text,
                                                                            ..Default::default()
                                                                        },
                                                                    );
                                                                    name_job.wrap.max_width =
                                                                        (name_right_limit
                                                                            - name_x
                                                                            - badge_reserve)
                                                                            .max(36.0);
                                                                    name_job.wrap.max_rows = 1;
                                                                    name_job.wrap.break_anywhere =
                                                                        true;
                                                                    name_job
                                                                        .wrap
                                                                        .overflow_character =
                                                                        Some('…');
                                                                    let name_g =
                                                                        painter.layout_job(name_job);
                                                                    let name_end_x =
                                                                        name_x + name_g.size().x;
                                                                    painter.galley(
                                                                        egui::Pos2::new(
                                                                            name_x,
                                                                            top_cy
                                                                                - name_g.size().y
                                                                                    * 0.5,
                                                                        ),
                                                                        name_g,
                                                                        t.text,
                                                                    );
                                                                    if let Some(bg) = host_badge {
                                                                        if name_end_x
                                                                            + 6.0
                                                                            + bg.size().x
                                                                            <= name_right_limit + 4.0
                                                                        {
                                                                            painter.galley(
                                                                                egui::Pos2::new(
                                                                                    name_end_x
                                                                                        + 6.0,
                                                                                    top_cy
                                                                                        - bg.size().y
                                                                                            * 0.5
                                                                                        + 0.5,
                                                                                ),
                                                                                bg,
                                                                                t.dim,
                                                                            );
                                                                        }
                                                                    }

                                                                    // Slim proportional share bar per app
                                                                    let sb_left = name_x;
                                                                    let sb_w = (up_right - sb_left)
                                                                        .max(20.0);
                                                                    let sb_r =
                                                                        egui::Rect::from_min_size(
                                                                            egui::Pos2::new(
                                                                                sb_left,
                                                                                rr.bottom() - 4.5,
                                                                            ),
                                                                            egui::vec2(sb_w, 2.5),
                                                                        );
                                                                    painter.rect_filled(
                                                                        sb_r, 1.5_f32, bar_track,
                                                                    );
                                                                    let app_tot =
                                                                        a.in_bytes + a.out_bytes;
                                                                    let fill_w = (sb_w
                                                                        * ((app_tot / max_app_total)
                                                                            .clamp(0.0, 1.0)
                                                                            as f32))
                                                                        .max(if app_tot > 0.0 {
                                                                            2.0
                                                                        } else {
                                                                            0.0
                                                                        });
                                                                    if fill_w > 0.0 {
                                                                        let in_part = if app_tot
                                                                            > 0.0
                                                                        {
                                                                            fill_w
                                                                                * ((a.in_bytes
                                                                                    / app_tot)
                                                                                    .clamp(0.0, 1.0)
                                                                                    as f32)
                                                                        } else {
                                                                            0.0
                                                                        };
                                                                        let out_part =
                                                                            (fill_w - in_part)
                                                                                .max(0.0);
                                                                        if in_part > 0.0 {
                                                                            painter.rect_filled(
                                                                                egui::Rect::from_min_size(
                                                                                    sb_r.min,
                                                                                    egui::vec2(in_part, 2.5),
                                                                                ),
                                                                                1.5_f32,
                                                                                t.in_c,
                                                                            );
                                                                        }
                                                                        if out_part > 0.0 {
                                                                            painter.rect_filled(
                                                                                egui::Rect::from_min_size(
                                                                                    egui::Pos2::new(
                                                                                        sb_r.left()
                                                                                            + in_part,
                                                                                        sb_r.top(),
                                                                                    ),
                                                                                    egui::vec2(out_part, 2.5),
                                                                                ),
                                                                                1.5_f32,
                                                                                t.out_c,
                                                                            );
                                                                        }
                                                                    }

                                                                    if rresp.clicked() {
                                                                        let _ = self.tx.send(
                                                                            UiMsg::AppDetail(Some((
                                                                                a.app_id,
                                                                                sd.t0 as i64,
                                                                                sd.t1 as i64,
                                                                            ))),
                                                                        );
                                                                    }
                                                                }
                                                            });

                                                        // ---- 5. TOP HOSTS section with consistent 16x16 icons ----
                                                        if !sd.hosts.is_empty() {
                                                            ui.add_space(7.0);
                                                            let (sep2, _) = ui.allocate_exact_size(
                                                                egui::vec2(inner_w, 1.0),
                                                                egui::Sense::hover(),
                                                            );
                                                            ui.painter()
                                                                .rect_filled(sep2, 0.0, hairline);
                                                            ui.add_space(7.0);
                                                            ui.label(
                                                                egui::RichText::new("TOP HOSTS")
                                                                    .size(9.5)
                                                                    .strong()
                                                                    .color(t.dim),
                                                            );
                                                            ui.add_space(4.0);

                                                            for h in sd.hosts.iter().take(3) {
                                                                let (h_icon, display_label) =
                                                                    classify_sel_host(
                                                                        &h.label,
                                                                        h.region.as_deref(),
                                                                    );
                                                                let (hr, hresp) = ui
                                                                    .allocate_exact_size(
                                                                        egui::vec2(inner_w, 22.0),
                                                                        egui::Sense::hover(),
                                                                    );
                                                                if hresp.hovered() {
                                                                    ui.painter().rect_filled(
                                                                        hr, 4.0_f32, row_hover,
                                                                    );
                                                                }
                                                                let hp = ui.painter_at(hr);
                                                                let cy = hr.center().y;
                                                                let icon_cx = hr.left() + 12.0;
                                                                match h_icon {
                                                                    RowIcon::Flag(ref code) => {
                                                                        let fr_i = egui::Rect::from_center_size(
                                                                            egui::Pos2::new(icon_cx, cy),
                                                                            egui::vec2(15.0, 10.5),
                                                                        );
                                                                        draw_flag(&hp, &fr_i, code);
                                                                    }
                                                                    RowIcon::Lan => {
                                                                        let lr_i = egui::Rect::from_center_size(
                                                                            egui::Pos2::new(icon_cx, cy),
                                                                            egui::vec2(14.0, 12.0),
                                                                        );
                                                                        draw_lan_icon(&hp, &lr_i);
                                                                    }
                                                                    _ => {
                                                                        let gr_i = egui::Rect::from_center_size(
                                                                            egui::Pos2::new(icon_cx, cy),
                                                                            egui::vec2(13.0, 13.0),
                                                                        );
                                                                        draw_globe_icon(
                                                                            &hp, &gr_i, t.dim,
                                                                        );
                                                                    }
                                                                }

                                                                let tot_g = hp.layout_no_wrap(
                                                                    fmt_b(h.in_bytes + h.out_bytes),
                                                                    egui::FontId::proportional(
                                                                        11.0,
                                                                    ),
                                                                    t.dim,
                                                                );
                                                                let tot_x = hr.right()
                                                                    - 6.0
                                                                    - tot_g.size().x;
                                                                hp.galley(
                                                                    egui::Pos2::new(
                                                                        tot_x,
                                                                        cy - tot_g.size().y * 0.5,
                                                                    ),
                                                                    tot_g,
                                                                    t.dim,
                                                                );

                                                                let lbl_x = hr.left() + 26.0;
                                                                let mut h_job =
                                                                    egui::text::LayoutJob::default();
                                                                h_job.append(
                                                                    &display_label,
                                                                    0.0,
                                                                    egui::TextFormat {
                                                                        font_id: egui::FontId::proportional(11.5),
                                                                        color: t.text,
                                                                        ..Default::default()
                                                                    },
                                                                );
                                                                h_job.wrap.max_width =
                                                                    (tot_x - lbl_x - 10.0)
                                                                        .max(40.0);
                                                                h_job.wrap.max_rows = 1;
                                                                h_job.wrap.break_anywhere = true;
                                                                h_job.wrap.overflow_character =
                                                                    Some('…');
                                                                let h_g = hp.layout_job(h_job);
                                                                hp.galley(
                                                                    egui::Pos2::new(
                                                                        lbl_x,
                                                                        cy - h_g.size().y * 0.5,
                                                                    ),
                                                                    h_g,
                                                                    t.text,
                                                                );

                                                                hresp.on_hover_text(format!(
                                                                    "{}  ·  ↓ {}   ↑ {}",
                                                                    display_label,
                                                                    fmt_b(h.in_bytes),
                                                                    fmt_b(h.out_bytes)
                                                                ));
                                                            }
                                                        }
                                                    });
                                            });
                                    }
                                }

                            }
                            _ => {
                                let msg = if snap.error.is_some() {
                                    "waiting for the collector…"
                                } else {
                                    "no traffic recorded in this range yet"
                                };
                                ui.add_space(ui.available_height() * 0.38);
                                ui.vertical_centered(|ui| ui.weak(msg));
                                ui.add_space(ui.available_height() * 0.38);
                            }
                        }
                    });
            });
}

    fn traffic_tab(&mut self, ctx: &egui::Context) {
        let t = self.theme();
        let dark_theme = t.text.r() > 128;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(t.bg)
                    .inner_margin(egui::Margin::symmetric(16.0, 4.0)),
            )
            .show(ctx, |ui| {
                let snap = self.snap.lock().unwrap().clone();
                let filter_lc = self.traffic_filter.trim().to_lowercase();
                let matches_filter = |name: &str, sub: Option<&str>| -> bool {
                    if filter_lc.is_empty() {
                        return true;
                    }
                    name.to_lowercase().contains(&filter_lc)
                        || sub.map_or(false, |s| s.to_lowercase().contains(&filter_lc))
                };

                let mut app_rows: Vec<TrafficRow> = snap
                    .apps
                    .iter()
                    .filter(|a| matches_filter(&a.name, None))
                    .map(|a| TrafficRow {
                        label: a.name.clone(),
                        sub: None,
                        icon: RowIcon::App(a.id),
                        in_bytes: a.in_bytes,
                        out_bytes: a.out_bytes,
                    })
                    .collect();

                let mut host_rows: Vec<TrafficRow> = snap
                    .hosts
                    .iter()
                    .filter_map(|h| {
                        let raw_reg = h
                            .region
                            .as_deref()
                            .map(|s| s.trim())
                            .filter(|s| !s.is_empty());
                        let is_lan = is_local_host(&h.label);
                        let (icon, region_label) = if let Some(code) = raw_reg {
                            let up = code.to_uppercase();
                            if flag_known(&up) {
                                (RowIcon::Flag(up.clone()), Some(country_name(&up)))
                            } else if up == "LAN" || is_lan {
                                (RowIcon::Lan, Some("Local Network".to_string()))
                            } else {
                                (RowIcon::Globe, Some(country_name(code)))
                            }
                        } else if is_lan {
                            (RowIcon::Lan, Some("Local Network".to_string()))
                        } else {
                            (RowIcon::Globe, None)
                        };
                        if !matches_filter(&h.label, region_label.as_deref()) {
                            return None;
                        }
                        Some(TrafficRow {
                            label: h.label.clone(),
                            sub: region_label,
                            icon,
                            in_bytes: h.in_bytes,
                            out_bytes: h.out_bytes,
                        })
                    })
                    .collect();

                let mut type_rows: Vec<TrafficRow> = snap
                    .type_data
                    .as_ref()
                    .map(group_totals)
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|(raw_name, i, o)| {
                        let label = traffic_type_label(&raw_name);
                        if !matches_filter(&label, Some(&raw_name)) {
                            return None;
                        }
                        Some(TrafficRow {
                            label,
                            sub: None,
                            icon: RowIcon::None,
                            in_bytes: i,
                            out_bytes: o,
                        })
                    })
                    .collect();

                let mut country_rows: Vec<TrafficRow> = snap
                    .country_data
                    .as_ref()
                    .map(group_totals)
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|(raw_code, i, o)| {
                        let code_up = raw_code.trim().to_uppercase();
                        let label = country_name(&raw_code);
                        if !matches_filter(&label, Some(&code_up)) {
                            return None;
                        }
                        let icon = if code_up == "LAN" {
                            RowIcon::Lan
                        } else if flag_known(&code_up) {
                            RowIcon::Flag(code_up)
                        } else {
                            RowIcon::Globe
                        };
                        Some(TrafficRow {
                            label,
                            sub: None,
                            icon,
                            in_bytes: i,
                            out_bytes: o,
                        })
                    })
                    .collect();

                sort_traffic_rows(&mut app_rows, self.traffic_sort);
                sort_traffic_rows(&mut host_rows, self.traffic_sort);
                sort_traffic_rows(&mut type_rows, self.traffic_sort);
                sort_traffic_rows(&mut country_rows, self.traffic_sort);

                let range_pair = snap
                    .traffic
                    .as_ref()
                    .map(|tr| (tr.from as i64, tr.to as i64));

                // Top header strip: title on left, legend + sort selector on right
                ui.horizontal(|ui| {
                    ui.strong(egui::RichText::new("Traffic").size(14.0).color(t.text));
                    ui.add_space(10.0);
                    if !filter_lc.is_empty() {
                        ui.label(
                            egui::RichText::new(format!(
                                "showing {} apps · {} hosts",
                                app_rows.len(),
                                host_rows.len()
                            ))
                            .size(11.5)
                            .color(t.dim),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        egui::ComboBox::from_id_source("traffic_sort")
                            .selected_text(self.traffic_sort.label())
                            .width(96.0)
                            .show_ui(ui, |ui| {
                                for k in SortKey::all() {
                                    ui.selectable_value(&mut self.traffic_sort, k, k.label());
                                }
                            });
                        ui.weak(egui::RichText::new("Sort").size(12.0).color(t.dim));
                        ui.add_space(14.0);
                        ui.label(egui::RichText::new("Download").size(11.5).color(t.dim));
                        let (dr, _) =
                            ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                        ui.painter().circle_filled(dr.center(), 3.5, t.in_c);
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("Upload").size(11.5).color(t.dim));
                        let (ur, _) =
                            ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                        ui.painter().circle_filled(ur.center(), 3.5, t.out_c);
                    });
                });
                ui.add_space(6.0);

                let hover_fill = if dark_theme {
                    srgb_alpha(egui::Color32::WHITE, 0.055)
                } else {
                    srgb_alpha(egui::Color32::BLACK, 0.045)
                };
                let bar_track = if dark_theme {
                    srgb_alpha(egui::Color32::WHITE, 0.045)
                } else {
                    srgb_alpha(egui::Color32::BLACK, 0.07)
                };
                let divider_col = if dark_theme {
                    srgb_alpha(egui::Color32::WHITE, 0.05)
                } else {
                    t.border
                };
                let val_color = if dark_theme {
                    egui::Color32::from_rgb(162, 174, 200)
                } else {
                    t.dim
                };

                let render_column = |app: &mut PacketlyApp,
                                     ui: &mut egui::Ui,
                                     col_id: &str,
                                     title: &str,
                                     rows: &[TrafficRow],
                                     col_h: f32| {
                    ui.vertical(|ui| {
                        ui.set_min_height(col_h);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(title)
                                    .size(13.0)
                                    .strong()
                                    .color(t.text),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(format!("{}", rows.len()))
                                            .size(11.0)
                                            .color(t.dim),
                                    );
                                },
                            );
                        });
                        ui.add_space(4.0);
                        let sep = ui.available_rect_before_wrap();
                        ui.painter().line_segment(
                            [
                                egui::Pos2::new(sep.left(), sep.top()),
                                egui::Pos2::new(sep.right(), sep.top()),
                            ],
                            egui::Stroke::new(1.0_f32, divider_col),
                        );
                        ui.add_space(5.0);

                        let scroll_h = (col_h - 32.0).max(80.0);
                        egui::ScrollArea::vertical()
                            .id_source(col_id)
                            .max_height(scroll_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                if rows.is_empty() {
                                    ui.add_space(12.0);
                                    ui.label(
                                        egui::RichText::new(if filter_lc.is_empty() {
                                            "No traffic in this range"
                                        } else {
                                            "No matches"
                                        })
                                        .size(12.0)
                                        .color(t.dim),
                                    );
                                    return;
                                }

                                let col_max = rows
                                    .iter()
                                    .map(|r| r.in_bytes + r.out_bytes)
                                    .fold(1.0_f64, f64::max);
                                let col_total = rows
                                    .iter()
                                    .map(|r| r.in_bytes + r.out_bytes)
                                    .sum::<f64>()
                                    .max(1.0);
                                let col_w = (ui.available_width() - 4.0).max(120.0);
                                let row_h = 32.0_f32;

                                for row in rows {
                                    let total = row.in_bytes + row.out_bytes;
                                    let clickable = matches!(row.icon, RowIcon::App(_));
                                    let sense = if clickable {
                                        egui::Sense::click()
                                    } else {
                                        egui::Sense::hover()
                                    };
                                    let (rect, resp) =
                                        ui.allocate_exact_size(egui::vec2(col_w, row_h), sense);
                                    let painter = ui.painter_at(rect);

                                    if resp.hovered() {
                                        painter.rect_filled(rect, 4.0, hover_fill);
                                        if clickable {
                                            ui.ctx()
                                                .set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                    }

                                    let pad_x = 6.0_f32;
                                    let content_cy = rect.top() + 12.5;
                                    let mut text_left = rect.left() + pad_x;

                                    match &row.icon {
                                        RowIcon::App(id) => {
                                            let ir = egui::Rect::from_center_size(
                                                egui::Pos2::new(text_left + 9.0, content_cy),
                                                egui::vec2(17.0, 17.0),
                                            );
                                            let icon =
                                                app.resolve_app_icon(ui.ctx(), *id, &row.label);
                                            paint_resolved_app_icon(&painter, ir, &icon, dark_theme);
                                            text_left += 24.0;
                                        }
                                        RowIcon::Flag(code) => {
                                            let fr = egui::Rect::from_center_size(
                                                egui::Pos2::new(text_left + 9.0, content_cy),
                                                egui::vec2(17.0, 11.5),
                                            );
                                            draw_flag(&painter, &fr, code);
                                            painter.rect_stroke(
                                                fr,
                                                1.0,
                                                egui::Stroke::new(
                                                    0.75_f32,
                                                    srgb_alpha(egui::Color32::BLACK, 0.35),
                                                ),
                                            );
                                            text_left += 24.0;
                                        }
                                        RowIcon::Lan => {
                                            let lr = egui::Rect::from_center_size(
                                                egui::Pos2::new(text_left + 9.0, content_cy),
                                                egui::vec2(17.0, 12.0),
                                            );
                                            draw_lan_icon(&painter, &lr);
                                            text_left += 24.0;
                                        }
                                        RowIcon::Globe => {
                                            let gr = egui::Rect::from_center_size(
                                                egui::Pos2::new(text_left + 9.0, content_cy),
                                                egui::vec2(15.0, 15.0),
                                            );
                                            draw_globe_icon(&painter, &gr, t.dim);
                                            text_left += 24.0;
                                        }
                                        RowIcon::None => {}
                                    }

                                    // Right-aligned byte figure
                                    let val_galley = painter.layout_no_wrap(
                                        fmt_b(total),
                                        egui::FontId::proportional(12.0),
                                        val_color,
                                    );
                                    let val_w = val_galley.size().x;
                                    let val_h = val_galley.size().y;
                                    let val_x = rect.right() - pad_x - val_w;
                                    painter.galley(
                                        egui::Pos2::new(val_x, content_cy - val_h * 0.5),
                                        val_galley,
                                        val_color,
                                    );

                                    // Single-line ellipsized name filling space between icon & value
                                    let name_max_w = (val_x - 10.0 - text_left).max(20.0);
                                    let mut job = egui::text::LayoutJob::default();
                                    job.append(
                                        &row.label,
                                        0.0,
                                        egui::TextFormat {
                                            font_id: egui::FontId::proportional(12.5),
                                            color: t.text,
                                            ..Default::default()
                                        },
                                    );
                                    job.wrap.max_width = name_max_w;
                                    job.wrap.max_rows = 1;
                                    job.wrap.break_anywhere = true;
                                    job.wrap.overflow_character = Some('…');
                                    let name_galley = painter.layout_job(job);
                                    let name_h = name_galley.size().y;
                                    painter.galley(
                                        egui::Pos2::new(text_left, content_cy - name_h * 0.5),
                                        name_galley,
                                        t.text,
                                    );

                                    // Bottom split Upload (blue) + Download (magenta) bar
                                    let bar_x0 = text_left;
                                    let bar_x1 = rect.right() - pad_x;
                                    let bar_w = (bar_x1 - bar_x0).max(1.0);
                                    let bar_y = rect.bottom() - 5.0;
                                    let bar_h = 2.5_f32;
                                    painter.rect_filled(
                                        egui::Rect::from_min_size(
                                            egui::Pos2::new(bar_x0, bar_y),
                                            egui::vec2(bar_w, bar_h),
                                        ),
                                        1.25,
                                        bar_track,
                                    );
                                    if total > 0.0 {
                                        let ratio = (total / col_max).clamp(0.0, 1.0) as f32;
                                        let fill_w = (bar_w * ratio).max(3.0).min(bar_w);
                                        let up_frac = (row.out_bytes / total).clamp(0.0, 1.0) as f32;
                                        let up_w = fill_w * up_frac;
                                        let down_w = (fill_w - up_w).max(0.0);
                                        if up_w > 0.5 {
                                            painter.rect_filled(
                                                egui::Rect::from_min_size(
                                                    egui::Pos2::new(bar_x0, bar_y),
                                                    egui::vec2(up_w, bar_h),
                                                ),
                                                1.25,
                                                t.out_c,
                                            );
                                        }
                                        if down_w > 0.5 {
                                            painter.rect_filled(
                                                egui::Rect::from_min_size(
                                                    egui::Pos2::new(bar_x0 + up_w, bar_y),
                                                    egui::vec2(down_w, bar_h),
                                                ),
                                                1.25,
                                                t.in_c,
                                            );
                                        }
                                    }

                                    if clickable && resp.clicked() {
                                        if let RowIcon::App(id) = row.icon {
                                            let (f, tt) = range_pair.unwrap_or((0, 0));
                                            let _ = app
                                                .tx
                                                .send(UiMsg::AppDetail(Some((id, f, tt))));
                                        }
                                    }

                                    resp.on_hover_ui(|ui| {
                                        ui.strong(
                                            egui::RichText::new(&row.label)
                                                .size(12.5)
                                                .color(t.text),
                                        );
                                        if let Some(sub) = &row.sub {
                                            ui.label(
                                                egui::RichText::new(sub).size(11.0).color(t.dim),
                                            );
                                        }
                                        ui.add_space(2.0);
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "↓ {}",
                                                    fmt_b(row.in_bytes)
                                                ))
                                                .size(11.5)
                                                .color(t.in_c),
                                            );
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "↑ {}",
                                                    fmt_b(row.out_bytes)
                                                ))
                                                .size(11.5)
                                                .color(t.out_c),
                                            );
                                            ui.weak(
                                                egui::RichText::new(format!(
                                                    "({:.1}%)",
                                                    (total / col_total * 100.0).min(100.0)
                                                ))
                                                .size(11.0)
                                                .color(t.dim),
                                            );
                                        });
                                        if clickable {
                                            ui.label(
                                                egui::RichText::new("Click for app details")
                                                    .size(10.5)
                                                    .color(t.dim),
                                            );
                                        }
                                    });
                                }
                            });
                    });
                };

                // Main deep-navy rounded Traffic card (matches Traffic Monitor surface)
                egui::Frame::none()
                    .fill(t.plot_bg)
                    .rounding(8.0)
                    .inner_margin(egui::Margin::symmetric(14.0, 12.0))
                    .show(ui, |ui| {
                        let avail_w = ui.available_width();
                        let avail_h = ui.available_height().max(200.0);

                        if avail_w >= 820.0 {
                            let gutter = 16.0_f32;
                            let col_w = ((avail_w - gutter * 3.0) / 4.0).max(160.0);
                            let top_y = ui.cursor().top();
                            let left_x = ui.cursor().left();
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = gutter;
                                ui.allocate_ui_with_layout(
                                    egui::vec2(col_w, avail_h),
                                    egui::Layout::top_down(egui::Align::LEFT),
                                    |ui| {
                                        render_column(
                                            self,
                                            ui,
                                            "tr_apps",
                                            "Apps",
                                            &app_rows,
                                            avail_h,
                                        );
                                    },
                                );
                                ui.allocate_ui_with_layout(
                                    egui::vec2(col_w, avail_h),
                                    egui::Layout::top_down(egui::Align::LEFT),
                                    |ui| {
                                        render_column(
                                            self,
                                            ui,
                                            "tr_hosts",
                                            "Hosts",
                                            &host_rows,
                                            avail_h,
                                        );
                                    },
                                );
                                ui.allocate_ui_with_layout(
                                    egui::vec2(col_w, avail_h),
                                    egui::Layout::top_down(egui::Align::LEFT),
                                    |ui| {
                                        render_column(
                                            self,
                                            ui,
                                            "tr_types",
                                            "Traffic Type",
                                            &type_rows,
                                            avail_h,
                                        );
                                    },
                                );
                                ui.allocate_ui_with_layout(
                                    egui::vec2(col_w, avail_h),
                                    egui::Layout::top_down(egui::Align::LEFT),
                                    |ui| {
                                        render_column(
                                            self,
                                            ui,
                                            "tr_countries",
                                            "Countries",
                                            &country_rows,
                                            avail_h,
                                        );
                                    },
                                );
                            });
                            // Subtle hairline vertical dividers between the 4 columns
                            for idx in 1..=3 {
                                let x = left_x + col_w * idx as f32 + gutter * (idx as f32 - 0.5);
                                ui.painter().line_segment(
                                    [
                                        egui::Pos2::new(x, top_y + 2.0),
                                        egui::Pos2::new(x, top_y + avail_h - 2.0),
                                    ],
                                    egui::Stroke::new(1.0_f32, divider_col),
                                );
                            }
                        } else {
                            // Responsive 2x2 grid for narrower windows
                            let gutter = 14.0_f32;
                            let col_w = ((avail_w - gutter) / 2.0).max(150.0);
                            let half_h = ((avail_h - 14.0) / 2.0).max(120.0);
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = gutter;
                                ui.allocate_ui_with_layout(
                                    egui::vec2(col_w, half_h),
                                    egui::Layout::top_down(egui::Align::LEFT),
                                    |ui| {
                                        render_column(
                                            self,
                                            ui,
                                            "tr_apps",
                                            "Apps",
                                            &app_rows,
                                            half_h,
                                        );
                                    },
                                );
                                ui.allocate_ui_with_layout(
                                    egui::vec2(col_w, half_h),
                                    egui::Layout::top_down(egui::Align::LEFT),
                                    |ui| {
                                        render_column(
                                            self,
                                            ui,
                                            "tr_hosts",
                                            "Hosts",
                                            &host_rows,
                                            half_h,
                                        );
                                    },
                                );
                            });
                            ui.add_space(12.0);
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = gutter;
                                ui.allocate_ui_with_layout(
                                    egui::vec2(col_w, half_h),
                                    egui::Layout::top_down(egui::Align::LEFT),
                                    |ui| {
                                        render_column(
                                            self,
                                            ui,
                                            "tr_types",
                                            "Traffic Type",
                                            &type_rows,
                                            half_h,
                                        );
                                    },
                                );
                                ui.allocate_ui_with_layout(
                                    egui::vec2(col_w, half_h),
                                    egui::Layout::top_down(egui::Align::LEFT),
                                    |ui| {
                                        render_column(
                                            self,
                                            ui,
                                            "tr_countries",
                                            "Countries",
                                            &country_rows,
                                            half_h,
                                        );
                                    },
                                );
                            });
                        }
                    });
            });
    }

    fn usage_tab(&mut self, ctx: &egui::Context) {
        let t = self.theme();
        let dark_theme = t.text.r() > 128;
        let card_border = if dark_theme {
            srgb_alpha(egui::Color32::WHITE, 0.06)
        } else {
            t.border
        };
        let divider_col = if dark_theme {
            srgb_alpha(egui::Color32::WHITE, 0.06)
        } else {
            t.border
        };
        let hover_fill = if dark_theme {
            srgb_alpha(egui::Color32::WHITE, 0.055)
        } else {
            srgb_alpha(egui::Color32::BLACK, 0.045)
        };
        let bar_track = if dark_theme {
            srgb_alpha(egui::Color32::WHITE, 0.055)
        } else {
            srgb_alpha(egui::Color32::BLACK, 0.075)
        };
        let is_elite = self.theme_kind == ThemeKind::Elite;
        let inset_fill = if is_elite {
            egui::Color32::from_rgb(24, 33, 50)
        } else {
            t.card2
        };
        let val_color = if is_elite {
            egui::Color32::from_rgb(186, 198, 224)
        } else if dark_theme {
            egui::Color32::from_rgb(200, 206, 212)
        } else {
            t.text
        };

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(t.bg)
                    .inner_margin(egui::Margin::symmetric(16.0, 6.0)),
            )
            .show(ctx, |ui| {
                let snap = self.snap.lock().unwrap().clone();
                let filter_lc = self.usage_filter.trim().to_lowercase();
                let total_apps_count = snap.usage_per_app.len();

                let mut rows: Vec<UsageAppRow> = snap
                    .usage_per_app
                    .iter()
                    .filter(|r| {
                        filter_lc.is_empty() || r.name.to_lowercase().contains(&filter_lc)
                    })
                    .cloned()
                    .collect();

                let tie_break_usage = |a: &UsageAppRow, b: &UsageAppRow| -> std::cmp::Ordering {
                    a.name
                        .to_lowercase()
                        .cmp(&b.name.to_lowercase())
                        .then_with(|| a.name.cmp(&b.name))
                        .then_with(|| a.id.cmp(&b.id))
                };
                match self.usage_sort {
                    SortKey::Total | SortKey::Hosts => rows.sort_by(|a, b| {
                        b.total_bytes
                            .partial_cmp(&a.total_bytes)
                            .unwrap_or(std::cmp::Ordering::Equal)
                            .then_with(|| tie_break_usage(a, b))
                    }),
                    SortKey::Down => rows.sort_by(|a, b| {
                        b.in_bytes
                            .partial_cmp(&a.in_bytes)
                            .unwrap_or(std::cmp::Ordering::Equal)
                            .then_with(|| tie_break_usage(a, b))
                    }),
                    SortKey::Up => rows.sort_by(|a, b| {
                        b.out_bytes
                            .partial_cmp(&a.out_bytes)
                            .unwrap_or(std::cmp::Ordering::Equal)
                            .then_with(|| tie_break_usage(a, b))
                    }),
                    SortKey::Name => rows.sort_by(tie_break_usage),
                }

                let total_all = snap.usage_total.max(0.0);
                let total_in = snap.usage_in.max(0.0);
                let total_out = snap.usage_out.max(0.0);
                let split_denom = (total_in + total_out).max(1.0);
                let down_pct = (total_in / split_denom * 100.0).clamp(0.0, 100.0);
                let up_pct = (total_out / split_denom * 100.0).clamp(0.0, 100.0);
                let top_app = snap.usage_per_app.first().cloned();
                let (ur_f, ur_t) = snap.usage_range;
                let period_lbl = self.period.label();

                // Top header bar
                ui.horizontal(|ui| {
                    ui.strong(egui::RichText::new("Usage").size(15.0).color(t.text));
                    ui.add_space(6.0);
                    egui::Frame::none()
                        .fill(inset_fill)
                        .stroke(egui::Stroke::new(1.0_f32, card_border))
                        .rounding(4.0)
                        .inner_margin(egui::Margin::symmetric(7.0, 2.0))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(period_lbl)
                                    .size(11.0)
                                    .color(t.accent),
                            );
                        });
                    ui.add_space(8.0);
                    let count_text = if filter_lc.is_empty() {
                        format!("{} apps", total_apps_count)
                    } else {
                        format!("{} of {} apps", rows.len(), total_apps_count)
                    };
                    ui.label(egui::RichText::new(count_text).size(11.5).color(t.dim));

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        egui::ComboBox::from_id_source("usage_sort")
                            .selected_text(self.usage_sort.label())
                            .width(96.0)
                            .show_ui(ui, |ui| {
                                for k in SortKey::all() {
                                    ui.selectable_value(&mut self.usage_sort, k, k.label());
                                }
                            });
                        ui.weak(egui::RichText::new("Sort").size(12.0).color(t.dim));
                        ui.add_space(14.0);
                        ui.label(egui::RichText::new("Download").size(11.5).color(t.dim));
                        let (dr, _) =
                            ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                        ui.painter().circle_filled(dr.center(), 3.5, t.in_c);
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("Upload").size(11.5).color(t.dim));
                        let (ur, _) =
                            ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                        ui.painter().circle_filled(ur.center(), 3.5, t.out_c);
                    });
                });
                ui.add_space(8.0);

                // KPI card helper
                let kpi_card_frame = || {
                    egui::Frame::none()
                        .fill(t.plot_bg)
                        .stroke(egui::Stroke::new(1.0_f32, card_border))
                        .rounding(8.0)
                        .inner_margin(egui::Margin::symmetric(14.0, 10.0))
                };

                let draw_kpi_total = |ui: &mut egui::Ui, w: f32| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(w, 74.0),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            kpi_card_frame().show(ui, |ui| {
                                ui.set_min_width((w - 28.0).max(80.0));
                                ui.set_min_height(54.0);
                                ui.label(
                                    egui::RichText::new("TOTAL TRAFFIC")
                                        .size(10.0)
                                        .strong()
                                        .color(t.dim),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    egui::RichText::new(fmt_b(total_all))
                                        .size(20.0)
                                        .strong()
                                        .color(t.text),
                                );
                                ui.add_space(4.0);
                                let bw = ui.available_width().max(20.0);
                                let (br, _) = ui.allocate_exact_size(
                                    egui::vec2(bw, 3.5),
                                    egui::Sense::hover(),
                                );
                                let p = ui.painter();
                                p.rect_filled(br, 1.75, bar_track);
                                if total_in + total_out > 0.0 {
                                    let up_w = br.width() * (total_out / split_denom) as f32;
                                    let dn_w = (br.width() - up_w).max(0.0);
                                    if up_w > 0.5 {
                                        p.rect_filled(
                                            egui::Rect::from_min_size(
                                                br.left_top(),
                                                egui::vec2(up_w, br.height()),
                                            ),
                                            1.75,
                                            t.out_c,
                                        );
                                    }
                                    if dn_w > 0.5 {
                                        p.rect_filled(
                                            egui::Rect::from_min_size(
                                                egui::Pos2::new(br.left() + up_w, br.top()),
                                                egui::vec2(dn_w, br.height()),
                                            ),
                                            1.75,
                                            t.in_c,
                                        );
                                    }
                                }
                            });
                        },
                    );
                };

                let draw_kpi_dir =
                    |ui: &mut egui::Ui, w: f32, title: &str, bytes: f64, pct: f64, col: egui::Color32| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(w, 74.0),
                            egui::Layout::top_down(egui::Align::LEFT),
                            |ui| {
                                kpi_card_frame().show(ui, |ui| {
                                    ui.set_min_width((w - 28.0).max(80.0));
                                    ui.set_min_height(54.0);
                                    ui.horizontal(|ui| {
                                        let (dr, _) = ui.allocate_exact_size(
                                            egui::vec2(7.0, 7.0),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().circle_filled(dr.center(), 3.2, col);
                                        ui.label(
                                            egui::RichText::new(title)
                                                .size(10.0)
                                                .strong()
                                                .color(t.dim),
                                        );
                                    });
                                    ui.add_space(2.0);
                                    ui.label(
                                        egui::RichText::new(fmt_b(bytes))
                                            .size(20.0)
                                            .strong()
                                            .color(col),
                                    );
                                    ui.label(
                                        egui::RichText::new(format!("{:.1}% of total", pct))
                                            .size(10.5)
                                            .color(t.dim),
                                    );
                                });
                            },
                        );
                    };

                let draw_kpi_top = |app: &mut PacketlyApp, ui: &mut egui::Ui, w: f32| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(w, 74.0),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            kpi_card_frame().show(ui, |ui| {
                                ui.set_min_width((w - 28.0).max(80.0));
                                ui.set_min_height(54.0);
                                ui.label(
                                    egui::RichText::new("TOP APPLICATION")
                                        .size(10.0)
                                        .strong()
                                        .color(t.dim),
                                );
                                ui.add_space(3.0);
                                if let Some(ref top) = top_app {
                                    let row_w = ui.available_width().max(40.0);
                                    let (rr, rresp) = ui.allocate_exact_size(
                                        egui::vec2(row_w, 22.0),
                                        egui::Sense::click(),
                                    );
                                    let p = ui.painter_at(rr);
                                    if rresp.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    let ir = egui::Rect::from_center_size(
                                        egui::Pos2::new(rr.left() + 9.0, rr.center().y),
                                        egui::vec2(18.0, 18.0),
                                    );
                                    let icon = app.resolve_app_icon(ui.ctx(), top.id, &top.name);
                                    paint_resolved_app_icon(&p, ir, &icon, dark_theme);
                                    let mut job = egui::text::LayoutJob::default();
                                    job.append(
                                        &top.name,
                                        0.0,
                                        egui::TextFormat {
                                            font_id: egui::FontId::proportional(14.0),
                                            color: t.text,
                                            ..Default::default()
                                        },
                                    );
                                    job.wrap.max_width = (row_w - 26.0).max(20.0);
                                    job.wrap.max_rows = 1;
                                    job.wrap.break_anywhere = true;
                                    job.wrap.overflow_character = Some('…');
                                    let g = p.layout_job(job);
                                    p.galley(
                                        egui::Pos2::new(
                                            rr.left() + 24.0,
                                            rr.center().y - g.size().y * 0.5,
                                        ),
                                        g,
                                        t.text,
                                    );
                                    if rresp.clicked() {
                                        let _ = app.tx.send(UiMsg::AppDetail(Some((
                                            top.id, ur_f, ur_t,
                                        ))));
                                    }
                                    let share = if total_all > 0.0 {
                                        (top.total_bytes / total_all * 100.0).clamp(0.0, 100.0)
                                    } else {
                                        0.0
                                    };
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{} · {:.1}% of total",
                                            fmt_b(top.total_bytes),
                                            share
                                        ))
                                        .size(10.5)
                                        .color(t.dim),
                                    );
                                } else {
                                    ui.label(
                                        egui::RichText::new("—").size(18.0).color(t.dim),
                                    );
                                    ui.label(
                                        egui::RichText::new("No activity yet")
                                            .size(10.5)
                                            .color(t.dim),
                                    );
                                }
                            });
                        },
                    );
                };

                // Applications breakdown card renderer
                let draw_apps_card = |app: &mut PacketlyApp, ui: &mut egui::Ui, w: f32, h: f32| {
                    egui::Frame::none()
                        .fill(t.plot_bg)
                        .stroke(egui::Stroke::new(1.0_f32, card_border))
                        .rounding(8.0)
                        .inner_margin(egui::Margin::symmetric(14.0, 12.0))
                        .show(ui, |ui| {
                            ui.set_min_width((w - 28.0).max(160.0));
                            ui.set_min_height((h - 24.0).max(140.0));
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("Applications")
                                        .size(13.5)
                                        .strong()
                                        .color(t.text),
                                );
                                ui.add_space(6.0);
                                ui.label(
                                    egui::RichText::new(format!("{}", rows.len()))
                                        .size(11.0)
                                        .color(t.dim),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new("Share · Total")
                                                .size(11.0)
                                                .color(t.dim),
                                        );
                                    },
                                );
                            });
                            ui.add_space(5.0);
                            let sep = ui.available_rect_before_wrap();
                            ui.painter().line_segment(
                                [
                                    egui::Pos2::new(sep.left(), sep.top()),
                                    egui::Pos2::new(sep.right(), sep.top()),
                                ],
                                egui::Stroke::new(1.0_f32, divider_col),
                            );
                            ui.add_space(6.0);

                            let scroll_h = (h - 58.0).max(120.0);
                            egui::ScrollArea::vertical()
                                .id_source("usage_apps_scroll")
                                .max_height(scroll_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    if rows.is_empty() {
                                        ui.add_space(18.0);
                                        ui.label(
                                            egui::RichText::new(if filter_lc.is_empty() {
                                                "No usage recorded in this period yet."
                                            } else {
                                                "No applications match your filter."
                                            })
                                            .size(12.5)
                                            .color(t.dim),
                                        );
                                        return;
                                    }

                                    let max_row = rows
                                        .iter()
                                        .map(|r| r.total_bytes)
                                        .fold(1.0_f64, f64::max);
                                    let row_w = (ui.available_width() - 4.0).max(180.0);
                                    let row_h = 38.0_f32;

                                    for (idx, row) in rows.iter().enumerate() {
                                        let (rect, resp) = ui.allocate_exact_size(
                                            egui::vec2(row_w, row_h),
                                            egui::Sense::click(),
                                        );
                                        let painter = ui.painter_at(rect);

                                        if resp.hovered() {
                                            painter.rect_filled(rect, 5.0, hover_fill);
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }

                                        let pad_x = 6.0_f32;
                                        let cy = rect.top() + 14.5;

                                        // Rank index
                                        let rank_text = format!("{}", idx + 1);
                                        painter.text(
                                            egui::Pos2::new(rect.left() + pad_x + 14.0, cy),
                                            egui::Align2::RIGHT_CENTER,
                                            rank_text,
                                            egui::FontId::proportional(11.0),
                                            t.dim,
                                        );

                                        // App icon (19x19)
                                        let icon_x = rect.left() + pad_x + 22.0;
                                        let ir = egui::Rect::from_center_size(
                                            egui::Pos2::new(icon_x + 9.5, cy),
                                            egui::vec2(19.0, 19.0),
                                        );
                                        let icon =
                                            app.resolve_app_icon(ui.ctx(), row.id, &row.name);
                                        paint_resolved_app_icon(&painter, ir, &icon, dark_theme);

                                        let text_left = icon_x + 26.0;

                                        // Right-aligned byte total
                                        let val_galley = painter.layout_no_wrap(
                                            fmt_b(row.total_bytes),
                                            egui::FontId::proportional(12.5),
                                            val_color,
                                        );
                                        let val_x = rect.right() - pad_x - val_galley.size().x;
                                        let val_h = val_galley.size().y;
                                        painter.galley(
                                            egui::Pos2::new(val_x, cy - val_h * 0.5),
                                            val_galley,
                                            val_color,
                                        );

                                        // Share percentage badge to the left of total
                                        let share_pct = if total_all > 0.0 {
                                            (row.total_bytes / total_all * 100.0).clamp(0.0, 100.0)
                                        } else {
                                            0.0
                                        };
                                        let share_str = if share_pct >= 0.1 {
                                            format!("{:.1}%", share_pct)
                                        } else {
                                            "<0.1%".to_string()
                                        };
                                        let share_galley = painter.layout_no_wrap(
                                            share_str,
                                            egui::FontId::proportional(11.0),
                                            t.dim,
                                        );
                                        let share_x = val_x - 10.0 - share_galley.size().x;
                                        let share_h = share_galley.size().y;
                                        if share_x > text_left + 44.0 {
                                            painter.galley(
                                                egui::Pos2::new(share_x, cy - share_h * 0.5),
                                                share_galley,
                                                t.dim,
                                            );
                                        }

                                        // Single-line ellipsized app name
                                        let name_right = if share_x > text_left + 44.0 {
                                            share_x - 10.0
                                        } else {
                                            val_x - 10.0
                                        };
                                        let name_max_w = (name_right - text_left).max(24.0);
                                        let mut job = egui::text::LayoutJob::default();
                                        job.append(
                                            &row.name,
                                            0.0,
                                            egui::TextFormat {
                                                font_id: egui::FontId::proportional(12.5),
                                                color: t.text,
                                                ..Default::default()
                                            },
                                        );
                                        job.wrap.max_width = name_max_w;
                                        job.wrap.max_rows = 1;
                                        job.wrap.break_anywhere = true;
                                        job.wrap.overflow_character = Some('…');
                                        let name_galley = painter.layout_job(job);
                                        let name_h = name_galley.size().y;
                                        painter.galley(
                                            egui::Pos2::new(text_left, cy - name_h * 0.5),
                                            name_galley,
                                            t.text,
                                        );

                                        // Bottom proportional split Upload (blue) + Download (magenta) bar
                                        let bar_x0 = text_left;
                                        let bar_x1 = rect.right() - pad_x;
                                        let bar_w = (bar_x1 - bar_x0).max(1.0);
                                        let bar_y = rect.bottom() - 6.5;
                                        let bar_h = 3.0_f32;
                                        painter.rect_filled(
                                            egui::Rect::from_min_size(
                                                egui::Pos2::new(bar_x0, bar_y),
                                                egui::vec2(bar_w, bar_h),
                                            ),
                                            1.5,
                                            bar_track,
                                        );
                                        if row.total_bytes > 0.0 {
                                            let ratio =
                                                (row.total_bytes / max_row).clamp(0.0, 1.0) as f32;
                                            let fill_w = (bar_w * ratio).max(3.5).min(bar_w);
                                            let row_sum = (row.in_bytes + row.out_bytes).max(1.0);
                                            let up_frac =
                                                (row.out_bytes / row_sum).clamp(0.0, 1.0) as f32;
                                            let up_w = fill_w * up_frac;
                                            let dn_w = (fill_w - up_w).max(0.0);
                                            if up_w > 0.5 {
                                                painter.rect_filled(
                                                    egui::Rect::from_min_size(
                                                        egui::Pos2::new(bar_x0, bar_y),
                                                        egui::vec2(up_w, bar_h),
                                                    ),
                                                    1.5,
                                                    t.out_c,
                                                );
                                            }
                                            if dn_w > 0.5 {
                                                painter.rect_filled(
                                                    egui::Rect::from_min_size(
                                                        egui::Pos2::new(bar_x0 + up_w, bar_y),
                                                        egui::vec2(dn_w, bar_h),
                                                    ),
                                                    1.5,
                                                    t.in_c,
                                                );
                                            }
                                        }

                                        if resp.clicked() {
                                            let _ = app.tx.send(UiMsg::AppDetail(Some((
                                                row.id, ur_f, ur_t,
                                            ))));
                                        }

                                        resp.on_hover_ui(|ui| {
                                            ui.strong(
                                                egui::RichText::new(&row.name)
                                                    .size(12.5)
                                                    .color(t.text),
                                            );
                                            ui.add_space(2.0);
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    egui::RichText::new(format!(
                                                        "↓ {}",
                                                        fmt_b(row.in_bytes)
                                                    ))
                                                    .size(11.5)
                                                    .color(t.in_c),
                                                );
                                                ui.label(
                                                    egui::RichText::new(format!(
                                                        "↑ {}",
                                                        fmt_b(row.out_bytes)
                                                    ))
                                                    .size(11.5)
                                                    .color(t.out_c),
                                                );
                                                ui.weak(
                                                    egui::RichText::new(format!(
                                                        "({:.1}% of total)",
                                                        share_pct
                                                    ))
                                                    .size(11.0)
                                                    .color(t.dim),
                                                );
                                            });
                                            ui.label(
                                                egui::RichText::new("Click for app details")
                                                    .size(10.5)
                                                    .color(t.dim),
                                            );
                                        });
                                    }
                                });
                        });
                };

                // Top apps distribution donut card
                let slice_palette = [
                    t.in_c,
                    t.out_c,
                    egui::Color32::from_rgb(139, 92, 246),
                    egui::Color32::from_rgb(45, 212, 191),
                    egui::Color32::from_rgb(245, 158, 11),
                    egui::Color32::from_rgb(100, 116, 139),
                ];

                let draw_donut_card = |app: &mut PacketlyApp, ui: &mut egui::Ui, w: f32| {
                    egui::Frame::none()
                        .fill(t.plot_bg)
                        .stroke(egui::Stroke::new(1.0_f32, card_border))
                        .rounding(8.0)
                        .inner_margin(egui::Margin::symmetric(14.0, 12.0))
                        .show(ui, |ui| {
                            ui.set_min_width((w - 28.0).max(160.0));
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("Usage Distribution")
                                        .size(13.5)
                                        .strong()
                                        .color(t.text),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new("Top 5 + Other")
                                                .size(11.0)
                                                .color(t.dim),
                                        );
                                    },
                                );
                            });
                            ui.add_space(5.0);
                            let sep = ui.available_rect_before_wrap();
                            ui.painter().line_segment(
                                [
                                    egui::Pos2::new(sep.left(), sep.top()),
                                    egui::Pos2::new(sep.right(), sep.top()),
                                ],
                                egui::Stroke::new(1.0_f32, divider_col),
                            );
                            ui.add_space(8.0);

                            // Build slices: top 5 apps + "Other"
                            let mut slices: Vec<(Option<i64>, String, f64, egui::Color32)> =
                                Vec::new();
                            let mut top_sum = 0.0_f64;
                            for (i, a) in snap.usage_per_app.iter().take(5).enumerate() {
                                if a.total_bytes > 0.0 {
                                    slices.push((
                                        Some(a.id),
                                        a.name.clone(),
                                        a.total_bytes,
                                        slice_palette[i],
                                    ));
                                    top_sum += a.total_bytes;
                                }
                            }
                            let other_b = (total_all - top_sum).max(0.0);
                            if other_b > 0.5 && snap.usage_per_app.len() > 5 {
                                slices.push((None, "Other".to_string(), other_b, slice_palette[5]));
                            }
                            let slice_total: f64 =
                                slices.iter().map(|s| s.2).sum::<f64>().max(1.0);

                            ui.horizontal_top(|ui| {
                                // Vector donut ring (118x118)
                                let ring_box = 118.0_f32;
                                let (ring_rect, _) = ui.allocate_exact_size(
                                    egui::vec2(ring_box, ring_box),
                                    egui::Sense::hover(),
                                );
                                let p = ui.painter_at(ring_rect);
                                let center = ring_rect.center();
                                let radius = 45.0_f32;
                                let thick = 11.5_f32;
                                p.circle_stroke(center, radius, egui::Stroke::new(thick, bar_track));

                                if !slices.is_empty() && total_all > 0.0 {
                                    let tau = std::f32::consts::TAU;
                                    let gap = if slices.len() > 1 { 0.04_f32 } else { 0.0 };
                                    let mut angle = -std::f32::consts::FRAC_PI_2;
                                    for (_, _, bytes, col) in &slices {
                                        let frac = (*bytes / slice_total) as f32;
                                        let sweep = (frac * tau - gap).max(0.025);
                                        let steps = ((sweep * 22.0).ceil() as usize).clamp(4, 72);
                                        let mut pts = Vec::with_capacity(steps + 1);
                                        for s in 0..=steps {
                                            let a = angle + sweep * (s as f32 / steps as f32);
                                            pts.push(egui::Pos2::new(
                                                center.x + radius * a.cos(),
                                                center.y + radius * a.sin(),
                                            ));
                                        }
                                        p.add(egui::Shape::line(pts, egui::Stroke::new(thick, *col)));
                                        angle += frac * tau;
                                    }
                                }

                                // Centered metric inside donut hole
                                p.text(
                                    egui::Pos2::new(center.x, center.y - 6.0),
                                    egui::Align2::CENTER_CENTER,
                                    fmt_b(total_all),
                                    egui::FontId::proportional(13.5),
                                    t.text,
                                );
                                p.text(
                                    egui::Pos2::new(center.x, center.y + 10.0),
                                    egui::Align2::CENTER_CENTER,
                                    "TOTAL",
                                    egui::FontId::proportional(9.0),
                                    t.dim,
                                );

                                ui.add_space(10.0);

                                // Legend list
                                let leg_w = (ui.available_width() - 2.0).max(90.0);
                                ui.vertical(|ui| {
                                    ui.set_min_width(leg_w);
                                    if slices.is_empty() {
                                        ui.add_space(36.0);
                                        ui.label(
                                            egui::RichText::new("No usage data yet")
                                                .size(11.5)
                                                .color(t.dim),
                                        );
                                    } else {
                                        for (opt_id, name, bytes, col) in &slices {
                                            let pct = (*bytes / slice_total * 100.0).clamp(0.0, 100.0);
                                            let sense = if opt_id.is_some() {
                                                egui::Sense::click()
                                            } else {
                                                egui::Sense::hover()
                                            };
                                            let (lr, lresp) = ui.allocate_exact_size(
                                                egui::vec2(leg_w, 19.5),
                                                sense,
                                            );
                                            let lp = ui.painter_at(lr);
                                            if lresp.hovered() {
                                                lp.rect_filled(lr, 3.5, hover_fill);
                                                if opt_id.is_some() {
                                                    ui.ctx().set_cursor_icon(
                                                        egui::CursorIcon::PointingHand,
                                                    );
                                                }
                                            }
                                            lp.circle_filled(
                                                egui::Pos2::new(lr.left() + 6.0, lr.center().y),
                                                3.5,
                                                *col,
                                            );
                                            let pct_g = lp.layout_no_wrap(
                                                format!("{:.1}%", pct),
                                                egui::FontId::proportional(11.0),
                                                val_color,
                                            );
                                            let pct_x = lr.right() - 4.0 - pct_g.size().x;
                                            let pct_h = pct_g.size().y;
                                            lp.galley(
                                                egui::Pos2::new(pct_x, lr.center().y - pct_h * 0.5),
                                                pct_g,
                                                val_color,
                                            );
                                            let mut job = egui::text::LayoutJob::default();
                                            job.append(
                                                name,
                                                0.0,
                                                egui::TextFormat {
                                                    font_id: egui::FontId::proportional(11.5),
                                                    color: t.text,
                                                    ..Default::default()
                                                },
                                            );
                                            job.wrap.max_width = (pct_x - lr.left() - 22.0).max(20.0);
                                            job.wrap.max_rows = 1;
                                            job.wrap.break_anywhere = true;
                                            job.wrap.overflow_character = Some('…');
                                            let ng = lp.layout_job(job);
                                            lp.galley(
                                                egui::Pos2::new(
                                                    lr.left() + 15.0,
                                                    lr.center().y - ng.size().y * 0.5,
                                                ),
                                                ng,
                                                t.text,
                                            );
                                            if let Some(aid) = opt_id {
                                                if lresp.clicked() {
                                                    let _ = app.tx.send(UiMsg::AppDetail(Some((
                                                        *aid, ur_f, ur_t,
                                                    ))));
                                                }
                                            }
                                            lresp.on_hover_text(format!(
                                                "{} — {} ({:.1}%)",
                                                name,
                                                fmt_b(*bytes),
                                                pct
                                            ));
                                        }
                                    }
                                });
                            });
                        });
                };

                // Data Quotas manager card
                let draw_quotas_card = |app: &mut PacketlyApp, ui: &mut egui::Ui, w: f32, min_h: f32| {
                    egui::Frame::none()
                        .fill(t.plot_bg)
                        .stroke(egui::Stroke::new(1.0_f32, card_border))
                        .rounding(8.0)
                        .inner_margin(egui::Margin::symmetric(14.0, 12.0))
                        .show(ui, |ui| {
                            ui.set_min_width((w - 28.0).max(160.0));
                            ui.set_min_height((min_h - 24.0).max(160.0));
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("Data Quotas")
                                        .size(13.5)
                                        .strong()
                                        .color(t.text),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let badge = if snap.quotas.is_empty() {
                                            "None active".to_string()
                                        } else {
                                            format!("{} active", snap.quotas.len())
                                        };
                                        ui.label(
                                            egui::RichText::new(badge).size(11.0).color(t.dim),
                                        );
                                    },
                                );
                            });
                            ui.add_space(5.0);
                            let sep = ui.available_rect_before_wrap();
                            ui.painter().line_segment(
                                [
                                    egui::Pos2::new(sep.left(), sep.top()),
                                    egui::Pos2::new(sep.right(), sep.top()),
                                ],
                                egui::Stroke::new(1.0_f32, divider_col),
                            );
                            ui.add_space(6.0);

                            // Active quota cards list
                            let list_max_h = (min_h - 165.0).max(76.0);
                            egui::ScrollArea::vertical()
                                .id_source("usage_quotas_scroll")
                                .max_height(list_max_h)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    if snap.quotas.is_empty() {
                                        ui.label(
                                            egui::RichText::new(
                                                "No data limits configured. Add a daily, weekly, or monthly cap below.",
                                            )
                                            .size(11.5)
                                            .color(t.dim),
                                        );
                                    } else {
                                        let emerald = egui::Color32::from_rgb(52, 211, 153);
                                        let amber = egui::Color32::from_rgb(245, 158, 11);
                                        for q in &snap.quotas {
                                            let pct = (q.ratio * 100.0).round() as i32;
                                            let bar_col = if q.ratio >= 1.0 {
                                                t.danger
                                            } else if q.ratio >= 0.75 {
                                                amber
                                            } else {
                                                emerald
                                            };
                                            egui::Frame::none()
                                                .fill(inset_fill)
                                                .stroke(egui::Stroke::new(1.0_f32, card_border))
                                                .rounding(6.0)
                                                .inner_margin(egui::Margin::symmetric(10.0, 8.0))
                                                .show(ui, |ui| {
                                                    ui.horizontal(|ui| {
                                                        if let Some(aid) = q.app_id {
                                                            let (ir, _) = ui.allocate_exact_size(
                                                                egui::vec2(15.0, 15.0),
                                                                egui::Sense::hover(),
                                                            );
                                                            let icon = app.resolve_app_icon(
                                                                ui.ctx(),
                                                                aid,
                                                                &q.app_name,
                                                            );
                                                            paint_resolved_app_icon(
                                                                ui.painter(),
                                                                ir,
                                                                &icon,
                                                                dark_theme,
                                                            );
                                                        } else {
                                                            let (ir, _) = ui.allocate_exact_size(
                                                                egui::vec2(15.0, 15.0),
                                                                egui::Sense::hover(),
                                                            );
                                                            draw_globe_icon(
                                                                ui.painter(),
                                                                &ir,
                                                                t.accent,
                                                            );
                                                        }
                                                        ui.label(
                                                            egui::RichText::new(&q.app_name)
                                                                .size(12.0)
                                                                .strong()
                                                                .color(t.text),
                                                        );
                                                        ui.label(
                                                            egui::RichText::new(
                                                                q.period.to_uppercase(),
                                                            )
                                                            .size(9.5)
                                                            .color(t.dim),
                                                        );
                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(
                                                                egui::Align::Center,
                                                            ),
                                                            |ui| {
                                                                if ui
                                                                    .small_button("✕")
                                                                    .on_hover_text("Delete quota")
                                                                    .clicked()
                                                                {
                                                                    let _ = app.tx.send(
                                                                        UiMsg::DeleteQuota {
                                                                            app_id: q.app_id,
                                                                            period: q.period.clone(),
                                                                        },
                                                                    );
                                                                }
                                                            },
                                                        );
                                                    });
                                                    ui.add_space(5.0);
                                                    let bw = ui.available_width().max(40.0);
                                                    let (br, _) = ui.allocate_exact_size(
                                                        egui::vec2(bw, 5.5),
                                                        egui::Sense::hover(),
                                                    );
                                                    let p = ui.painter();
                                                    p.rect_filled(br, 2.75, bar_track);
                                                    let fill_w = (br.width()
                                                        * q.ratio.clamp(0.0, 1.0) as f32)
                                                        .max(if q.used > 0.0 { 3.0 } else { 0.0 })
                                                        .min(br.width());
                                                    if fill_w > 0.5 {
                                                        p.rect_filled(
                                                            egui::Rect::from_min_size(
                                                                br.left_top(),
                                                                egui::vec2(fill_w, br.height()),
                                                            ),
                                                            2.75,
                                                            bar_col,
                                                        );
                                                    }
                                                    ui.add_space(4.0);
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            egui::RichText::new(format!(
                                                                "{} / {}",
                                                                fmt_b(q.used),
                                                                fmt_b(q.limit)
                                                            ))
                                                            .size(11.0)
                                                            .color(t.dim),
                                                        );
                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(
                                                                egui::Align::Center,
                                                            ),
                                                            |ui| {
                                                                let status_txt = if q.ratio >= 1.0 {
                                                                    format!("OVER · {}%", pct)
                                                                } else {
                                                                    format!("{}%", pct)
                                                                };
                                                                ui.label(
                                                                    egui::RichText::new(status_txt)
                                                                        .size(11.0)
                                                                        .strong()
                                                                        .color(bar_col),
                                                                );
                                                            },
                                                        );
                                                    });
                                                });
                                            ui.add_space(6.0);
                                        }
                                    }
                                });

                            ui.add_space(6.0);
                            let sep2 = ui.available_rect_before_wrap();
                            ui.painter().line_segment(
                                [
                                    egui::Pos2::new(sep2.left(), sep2.top()),
                                    egui::Pos2::new(sep2.right(), sep2.top()),
                                ],
                                egui::Stroke::new(1.0_f32, divider_col),
                            );
                            ui.add_space(8.0);

                            // Add / Update Quota form
                            ui.label(
                                egui::RichText::new("SET / UPDATE QUOTA")
                                    .size(10.0)
                                    .strong()
                                    .color(t.dim),
                            );
                            ui.add_space(4.0);

                            let app_label = if app.quota_app.is_empty() {
                                "All apps (global)".to_string()
                            } else {
                                snap.all_apps
                                    .iter()
                                    .find(|(id, _)| id.to_string() == app.quota_app)
                                    .map(|(_, n)| n.clone())
                                    .unwrap_or_else(|| "Selected app".to_string())
                            };
                            let full_w = (ui.available_width() - 4.0).max(140.0);
                            egui::ComboBox::from_id_source("quota_app")
                                .selected_text(app_label)
                                .width(full_w)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut app.quota_app,
                                        String::new(),
                                        "All apps (global)",
                                    );
                                    for (id, name) in &snap.all_apps {
                                        ui.selectable_value(
                                            &mut app.quota_app,
                                            id.to_string(),
                                            name,
                                        );
                                    }
                                });
                            ui.add_space(5.0);
                            let mut submit_quota = false;
                            ui.horizontal(|ui| {
                                egui::ComboBox::from_id_source("quota_period")
                                    .selected_text(match app.quota_period.as_str() {
                                        "weekly" => "Weekly",
                                        "monthly" => "Monthly",
                                        _ => "Daily",
                                    })
                                    .width(78.0)
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut app.quota_period,
                                            "daily".into(),
                                            "Daily",
                                        );
                                        ui.selectable_value(
                                            &mut app.quota_period,
                                            "weekly".into(),
                                            "Weekly",
                                        );
                                        ui.selectable_value(
                                            &mut app.quota_period,
                                            "monthly".into(),
                                            "Monthly",
                                        );
                                    });
                                let te = ui.add(
                                    egui::TextEdit::singleline(&mut app.quota_value)
                                        .desired_width(64.0)
                                        .hint_text("Limit"),
                                );
                                if te.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                {
                                    submit_quota = true;
                                }
                                egui::ComboBox::from_id_source("quota_unit")
                                    .selected_text(if app.quota_unit == 1_000_000_000 {
                                        "GB"
                                    } else {
                                        "MB"
                                    })
                                    .width(50.0)
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut app.quota_unit, 1_000_000, "MB");
                                        ui.selectable_value(&mut app.quota_unit, 1_000_000_000, "GB");
                                    });
                                let set_txt = if app.theme_kind == ThemeKind::Elite {
                                    egui::Color32::from_rgb(15, 21, 36)
                                } else {
                                    egui::Color32::WHITE
                                };
                                let btn = egui::Button::new(
                                    egui::RichText::new("Set")
                                        .color(set_txt)
                                        .strong(),
                                )
                                .fill(t.accent);
                                if ui.add(btn).clicked() {
                                    submit_quota = true;
                                }
                            });

                            if submit_quota {
                                match app.quota_value.trim().parse::<f64>() {
                                    Ok(n) if n > 0.0 && n.is_finite() => {
                                        let app_id = if app.quota_app.is_empty() {
                                            None
                                        } else {
                                            app.quota_app.parse::<i64>().ok()
                                        };
                                        let limit_bytes = (n * app.quota_unit as f64).round() as i64;
                                        {
                                            let mut f = app.flags.lock().unwrap();
                                            f.quota_err = None;
                                        }
                                        let _ = app.tx.send(UiMsg::SetQuota {
                                            app_id,
                                            period: app.quota_period.clone(),
                                            limit_bytes,
                                        });
                                        app.quota_value.clear();
                                        app.quota_err = None;
                                    }
                                    _ => {
                                        app.quota_err =
                                            Some("Enter a positive number (e.g. 5 or 500)".into());
                                    }
                                }
                            }
                            let remote_err = app.flags.lock().unwrap().quota_err.clone();
                            if let Some(ref err) = app.quota_err.as_ref().or(remote_err.as_ref()) {
                                ui.add_space(3.0);
                                ui.label(
                                    egui::RichText::new(err.as_str())
                                        .size(11.0)
                                        .color(t.danger),
                                );
                            }
                        });
                };

                // Responsive master layout
                let avail_w = ui.available_width();
                let gap = 12.0_f32;

                if avail_w >= 860.0 {
                    // 4-up KPI summary strip
                    let kpi_w = ((avail_w - gap * 3.0) / 4.0).max(160.0);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        draw_kpi_total(ui, kpi_w);
                        draw_kpi_dir(ui, kpi_w, "DOWNLOAD", total_in, down_pct, t.in_c);
                        draw_kpi_dir(ui, kpi_w, "UPLOAD", total_out, up_pct, t.out_c);
                        draw_kpi_top(self, ui, kpi_w);
                    });
                    ui.add_space(12.0);

                    // 2-column main workspace (62% Applications | 38% Donut + Quotas)
                    let main_h = ui.available_height().max(320.0);
                    let left_w = ((avail_w - gap) * 0.61).max(340.0);
                    let right_w = (avail_w - gap - left_w).max(260.0);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        ui.allocate_ui_with_layout(
                            egui::vec2(left_w, main_h),
                            egui::Layout::top_down(egui::Align::LEFT),
                            |ui| {
                                draw_apps_card(self, ui, left_w, main_h);
                            },
                        );
                        ui.allocate_ui_with_layout(
                            egui::vec2(right_w, main_h),
                            egui::Layout::top_down(egui::Align::LEFT),
                            |ui| {
                                draw_donut_card(self, ui, right_w);
                                ui.add_space(12.0);
                                let rem_h = ui.available_height().max(180.0);
                                draw_quotas_card(self, ui, right_w, rem_h);
                            },
                        );
                    });
                } else {
                    // Narrow responsive stacked layout
                    egui::ScrollArea::vertical()
                        .id_source("usage_narrow_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let w = ui.available_width();
                            let kpi_w = ((w - gap) / 2.0).max(140.0);
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                draw_kpi_total(ui, kpi_w);
                                draw_kpi_dir(ui, kpi_w, "DOWNLOAD", total_in, down_pct, t.in_c);
                            });
                            ui.add_space(8.0);
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                draw_kpi_dir(ui, kpi_w, "UPLOAD", total_out, up_pct, t.out_c);
                                draw_kpi_top(self, ui, kpi_w);
                            });
                            ui.add_space(12.0);
                            draw_donut_card(self, ui, w);
                            ui.add_space(12.0);
                            draw_quotas_card(self, ui, w, 240.0);
                            ui.add_space(12.0);
                            draw_apps_card(self, ui, w, 360.0);
                        });
                }
            });
    }

    fn alerts_tab(&mut self, ctx: &egui::Context) {
        let t = self.theme();
        let dark = t.text.r() > 128;
        let snap = self.snap.lock().unwrap().clone();

        // Colors tailored to Elite / Dark / Light themes matching the reference layout
        let card_bg = if dark { t.plot_bg } else { t.card };
        let row_hover = if dark {
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 11)
        } else {
            egui::Color32::from_rgba_unmultiplied(15, 23, 42, 10)
        };
        let row_expanded_bg = if dark {
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 7)
        } else {
            egui::Color32::from_rgba_unmultiplied(15, 23, 42, 6)
        };
        let divider_col = if dark {
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 16)
        } else {
            t.border
        };
        let is_elite = self.theme_kind == ThemeKind::Elite;
        let pill_bg = t.card2;
        let pill_hover = if is_elite {
            egui::Color32::from_rgb(42, 54, 80)
        } else if dark {
            egui::Color32::from_rgb(36, 42, 39)
        } else {
            egui::Color32::from_rgb(232, 238, 240)
        };
        let strong_col = if is_elite {
            egui::Color32::from_rgb(242, 246, 255)
        } else if dark {
            t.text
        } else {
            egui::Color32::from_rgb(15, 23, 42)
        };
        let body_col = if is_elite {
            egui::Color32::from_rgb(178, 189, 210)
        } else if dark {
            t.dim
        } else {
            egui::Color32::from_rgb(75, 85, 99)
        };

        // Pre-compute time cutoff & live counts for the dropdown menu
        let now_sec = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        let cutoff = self.alert_range.seconds().map(|s| now_sec - s);

        let mut cnt_all = 0usize;
        let mut cnt_important = 0usize;
        let mut cnt_logs = 0usize;
        let mut cnt_first = 0usize;
        let mut cnt_appinfo = 0usize;
        let mut cnt_quota = 0usize;
        for e in &snap.events {
            if let Some(c) = cutoff {
                if e.ts < c {
                    continue;
                }
            }
            cnt_all += 1;
            if alert_is_log(e) {
                cnt_logs += 1;
            } else {
                cnt_important += 1;
            }
            match e.kind {
                1 => cnt_first += 1,
                2 | 3 | 4 => cnt_quota += 1,
                5 | 6 | 7 => cnt_appinfo += 1,
                _ => {}
            }
        }

        let mut filter_btn_rect = egui::Rect::NOTHING;
        let mut range_btn_rect = egui::Rect::NOTHING;
        let mut just_opened_filter = false;
        let mut just_opened_range = false;

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(t.bg)
                    .inner_margin(egui::Margin::symmetric(20.0, 12.0)),
            )
            .show(ctx, |ui| {
                // ---- Top filter toolbar (matches reference: Important ▾ | All Time ▾ ... Mark all as read | Search) ----
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;

                    // Severity / Alert Type dropdown pill
                    let flabel = self.alert_filter.label();
                    let fl_w = (ui
                        .painter()
                        .layout_no_wrap(
                            flabel.to_string(),
                            egui::FontId::proportional(12.5),
                            t.text,
                        )
                        .size()
                        .x
                        + 42.0)
                        .max(106.0);
                    let (frect, fresp) = ui.allocate_exact_size(
                        egui::vec2(fl_w, 30.0),
                        egui::Sense::click(),
                    );
                    filter_btn_rect = frect;
                    let ffill = if self.alert_filter_open || fresp.hovered() {
                        pill_hover
                    } else {
                        pill_bg
                    };
                    let fp = ui.painter();
                    fp.rect_filled(frect, 15.0, ffill);
                    fp.rect_stroke(
                        frect,
                        15.0,
                        egui::Stroke::new(
                            1.0_f32,
                            if self.alert_filter_open { t.accent } else { t.border },
                        ),
                    );
                    let fg = fp.layout_no_wrap(
                        flabel.to_string(),
                        egui::FontId::proportional(12.5),
                        strong_col,
                    );
                    fp.galley(
                        egui::Pos2::new(frect.left() + 14.0, frect.center().y - fg.size().y * 0.5),
                        fg,
                        strong_col,
                    );
                    draw_chevron_down(
                        fp,
                        egui::Pos2::new(frect.right() - 15.0, frect.center().y + 0.5),
                        t.dim,
                    );
                    if fresp.clicked() {
                        self.alert_filter_open = !self.alert_filter_open;
                        self.alert_range_open = false;
                        just_opened_filter = true;
                    }

                    // Time Range dropdown pill
                    let rlabel = self.alert_range.label();
                    let rl_w = (ui
                        .painter()
                        .layout_no_wrap(
                            rlabel.to_string(),
                            egui::FontId::proportional(12.5),
                            t.text,
                        )
                        .size()
                        .x
                        + 42.0)
                        .max(94.0);
                    let (rrect, rresp) = ui.allocate_exact_size(
                        egui::vec2(rl_w, 30.0),
                        egui::Sense::click(),
                    );
                    range_btn_rect = rrect;
                    let rfill = if self.alert_range_open || rresp.hovered() {
                        pill_hover
                    } else {
                        pill_bg
                    };
                    let rp = ui.painter();
                    rp.rect_filled(rrect, 15.0, rfill);
                    rp.rect_stroke(
                        rrect,
                        15.0,
                        egui::Stroke::new(
                            1.0_f32,
                            if self.alert_range_open { t.accent } else { t.border },
                        ),
                    );
                    let rg = rp.layout_no_wrap(
                        rlabel.to_string(),
                        egui::FontId::proportional(12.5),
                        strong_col,
                    );
                    rp.galley(
                        egui::Pos2::new(rrect.left() + 14.0, rrect.center().y - rg.size().y * 0.5),
                        rg,
                        strong_col,
                    );
                    draw_chevron_down(
                        rp,
                        egui::Pos2::new(rrect.right() - 15.0, rrect.center().y + 0.5),
                        t.dim,
                    );
                    if rresp.clicked() {
                        self.alert_range_open = !self.alert_range_open;
                        self.alert_filter_open = false;
                        just_opened_range = true;
                    }

                    // Right-aligned controls: Search pill + Mark all as read pill
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;

                        // Search box wrapped in a sleek pill frame
                        egui::Frame::none()
                            .fill(pill_bg)
                            .rounding(15.0)
                            .stroke(egui::Stroke::new(1.0_f32, t.border))
                            .inner_margin(egui::Margin {
                                left: 10.0,
                                right: 8.0,
                                top: 3.0,
                                bottom: 3.0,
                            })
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    let (s_rect, _) = ui.allocate_exact_size(
                                        egui::vec2(14.0, 22.0),
                                        egui::Sense::hover(),
                                    );
                                    draw_search_icon(ui.painter(), s_rect.center(), t.dim);
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.alert_search)
                                            .hint_text("Search")
                                            .frame(false)
                                            .desired_width(175.0),
                                    );
                                    if !self.alert_search.is_empty()
                                        && ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("✕")
                                                        .size(11.0)
                                                        .color(t.dim),
                                                )
                                                .frame(false),
                                            )
                                            .clicked()
                                    {
                                        self.alert_search.clear();
                                    }
                                });
                            });

                        // Mark all as read pill button
                        let has_unread = snap.unseen > 0
                            || snap.events.iter().any(|e| e.id > snap.events_seen_id);
                        let (mrect, mresp) = ui.allocate_exact_size(
                            egui::vec2(132.0, 30.0),
                            if has_unread {
                                egui::Sense::click()
                            } else {
                                egui::Sense::hover()
                            },
                        );
                        let mfill = if has_unread && mresp.hovered() {
                            pill_hover
                        } else {
                            pill_bg
                        };
                        let mtext_col = if has_unread { strong_col } else { t.dim };
                        let mp = ui.painter();
                        mp.rect_filled(mrect, 15.0, mfill);
                        mp.rect_stroke(mrect, 15.0, egui::Stroke::new(1.0_f32, t.border));
                        let mg = mp.layout_no_wrap(
                            "Mark all as read".to_string(),
                            egui::FontId::proportional(12.2),
                            mtext_col,
                        );
                        mp.galley(
                            egui::Pos2::new(
                                mrect.center().x - mg.size().x * 0.5,
                                mrect.center().y - mg.size().y * 0.5,
                            ),
                            mg,
                            mtext_col,
                        );
                        if has_unread && mresp.clicked() {
                            let _ = self.tx.send(UiMsg::MarkAlertsSeen);
                        }
                    });
                });

                ui.add_space(12.0);

                // ---- Filter & group alerts by local calendar date ----
                let search_q = self.alert_search.trim().to_lowercase();
                let active_filter = self.alert_filter;
                let seen_id = snap.events_seen_id;
                let today = chrono::Local::now().date_naive();

                let mut groups: Vec<(String, Vec<(&EventRow, ParsedAlert)>)> = Vec::new();
                for e in &snap.events {
                    if let Some(c) = cutoff {
                        if e.ts < c {
                            continue;
                        }
                    }
                    if !alert_matches_filter(e, active_filter) {
                        continue;
                    }
                    let parsed = parse_alert(e);
                    if !search_q.is_empty() {
                        let cat = alert_category(e.kind).to_lowercase();
                        let hay_plain = parsed.plain.to_lowercase();
                        let hay_path = parsed.path.as_deref().unwrap_or("").to_lowercase();
                        let hay_pub = parsed.publisher.as_deref().unwrap_or("").to_lowercase();
                        let hay_ver = parsed.version.as_deref().unwrap_or("").to_lowercase();
                        if !hay_plain.contains(&search_q)
                            && !cat.contains(&search_q)
                            && !hay_path.contains(&search_q)
                            && !hay_pub.contains(&search_q)
                            && !hay_ver.contains(&search_q)
                        {
                            continue;
                        }
                    }
                    let (_date, heading) = alert_date_heading(e.ts, today);
                    if let Some(last) = groups.last_mut() {
                        if last.0 == heading {
                            last.1.push((e, parsed));
                            continue;
                        }
                    }
                    groups.push((heading, vec![(e, parsed)]));
                }

                // ---- Main grouped timeline feed ----
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if groups.is_empty() {
                            ui.add_space(36.0);
                            egui::Frame::none()
                                .fill(card_bg)
                                .rounding(8.0)
                                .stroke(egui::Stroke::new(1.0_f32, t.border))
                                .inner_margin(egui::Margin::symmetric(28.0, 32.0))
                                .show(ui, |ui| {
                                    ui.set_min_width((ui.available_width() - 4.0).max(260.0));
                                    ui.vertical_centered(|ui| {
                                        let msg = if snap.events.is_empty() {
                                            "No alerts recorded yet".to_string()
                                        } else if !search_q.is_empty() {
                                            format!("No alerts matching \"{}\"", self.alert_search.trim())
                                        } else if active_filter == AlertFilter::Important && cnt_logs > 0 {
                                            format!(
                                                "No important alerts in this range ({} background log entries hidden)",
                                                cnt_logs
                                            )
                                        } else {
                                            "No alerts match the current filter".to_string()
                                        };
                                        ui.label(
                                            egui::RichText::new(msg)
                                                .size(13.5)
                                                .color(body_col),
                                        );
                                        if active_filter != AlertFilter::All
                                            || self.alert_range != AlertRange::AllTime
                                            || !self.alert_search.is_empty()
                                        {
                                            ui.add_space(10.0);
                                            if ui.button("Show All Alerts").clicked() {
                                                self.alert_filter = AlertFilter::All;
                                                self.alert_range = AlertRange::AllTime;
                                                self.alert_search.clear();
                                            }
                                        }
                                    });
                                });
                            return;
                        }

                        let mut open_detail_req: Option<(i64, i64, i64)> = None;
                        let mut toggle_expand_id: Option<i64> = None;

                        for (g_idx, (heading, rows)) in groups.iter().enumerate() {
                            if g_idx > 0 {
                                ui.add_space(16.0);
                            }
                            ui.label(
                                egui::RichText::new(heading)
                                    .size(12.5)
                                    .strong()
                                    .color(strong_col),
                            );
                            ui.add_space(8.0);

                            egui::Frame::none()
                                .fill(card_bg)
                                .rounding(8.0)
                                .stroke(egui::Stroke::new(1.0_f32, t.border))
                                .inner_margin(egui::Margin::same(0.0))
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    let card_w = ui.available_width();

                                    for (idx, (e, parsed)) in rows.iter().enumerate() {
                                        let is_expanded = self.alert_expanded == Some(e.id);
                                        let is_log = alert_is_log(e);
                                        let is_unread = e.id > seen_id;

                                        // Hairline row separator
                                        if idx > 0 {
                                            let (sep_rect, _) = ui.allocate_exact_size(
                                                egui::vec2(card_w, 1.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().rect_filled(sep_rect, 0.0, divider_col);
                                        }

                                        let row_h = 56.0;
                                        let (rect, resp) = ui.allocate_exact_size(
                                            egui::vec2(card_w, row_h),
                                            egui::Sense::click(),
                                        );

                                        if resp.hovered() || is_expanded {
                                            let r_round = if rows.len() == 1 && !is_expanded {
                                                8.0
                                            } else {
                                                0.0
                                            };
                                            ui.painter().rect_filled(
                                                rect,
                                                r_round,
                                                if resp.hovered() {
                                                    row_hover
                                                } else {
                                                    row_expanded_bg
                                                },
                                            );
                                        }

                                        // Fetch app icon before taking painter reference
                                        let app_icon = e.app_id.map(|aid| {
                                            self.resolve_app_icon(ctx, aid, &parsed.app_display)
                                        });

                                        let painter = ui.painter_at(rect);
                                        let cy = rect.center().y;

                                        // 1. Left circular severity/type badge + unread red dot
                                        let badge_cx = rect.left() + 34.0;
                                        draw_alert_badge(
                                            &painter,
                                            egui::Pos2::new(badge_cx, cy),
                                            13.0,
                                            e.kind,
                                            is_log,
                                            is_unread,
                                            &t,
                                        );

                                        // 2. Inline app icon (18×18)
                                        let icon_x = badge_cx + 26.0;
                                        let icon_slot = egui::Rect::from_center_size(
                                            egui::Pos2::new(icon_x + 9.0, cy),
                                            egui::vec2(18.0, 18.0),
                                        );
                                        if let Some(ref icon) = app_icon {
                                            paint_resolved_app_icon(&painter, icon_slot, icon, dark);
                                        } else if matches!(e.kind, 2 | 3 | 4) && e.app_id.is_none() {
                                            draw_globe_icon(&painter, &icon_slot, t.accent);
                                        } else {
                                            draw_no_icon_app(&painter, icon_slot, dark);
                                        }

                                        // 3. Right-aligned two-line metadata (category + exact clock time)
                                        let right_pad = 20.0;
                                        let meta_right = rect.right() - right_pad;
                                        let cat_str = alert_category(e.kind);
                                        let time_str = alert_clock_str(e.ts);

                                        let cat_galley = painter.layout_no_wrap(
                                            cat_str.to_string(),
                                            egui::FontId::proportional(11.5),
                                            t.dim,
                                        );
                                        let time_galley = painter.layout_no_wrap(
                                            time_str,
                                            egui::FontId::proportional(11.0),
                                            if self.theme_kind == ThemeKind::Elite {
                                                egui::Color32::from_rgb(122, 134, 158)
                                            } else {
                                                t.dim
                                            },
                                        );
                                        let meta_w = cat_galley
                                            .size()
                                            .x
                                            .max(time_galley.size().x)
                                            .max(120.0);

                                        painter.galley(
                                            egui::Pos2::new(
                                                meta_right - cat_galley.size().x,
                                                cy - cat_galley.size().y - 1.5,
                                            ),
                                            cat_galley,
                                            t.dim,
                                        );
                                        painter.galley(
                                            egui::Pos2::new(
                                                meta_right - time_galley.size().x,
                                                cy + 2.0,
                                            ),
                                            time_galley,
                                            t.dim,
                                        );

                                        // 4. Rich formatted message with bold spans
                                        let text_left = icon_slot.right() + 10.0;
                                        let text_max_w =
                                            (meta_right - meta_w - 20.0 - text_left).max(80.0);
                                        let mut job = egui::text::LayoutJob::default();
                                        for (seg, bold) in &parsed.segments {
                                            let fmt = if *bold {
                                                egui::TextFormat {
                                                    font_id: egui::FontId::new(
                                                        13.0,
                                                        egui::FontFamily::Name("bold".into()),
                                                    ),
                                                    color: strong_col,
                                                    ..Default::default()
                                                }
                                            } else {
                                                egui::TextFormat {
                                                    font_id: egui::FontId::proportional(13.0),
                                                    color: body_col,
                                                    ..Default::default()
                                                }
                                            };
                                            job.append(seg, 0.0, fmt);
                                        }
                                        job.wrap.max_width = text_max_w;
                                        job.wrap.max_rows = 1;
                                        job.wrap.break_anywhere = true;
                                        job.wrap.overflow_character = Some('…');
                                        let msg_galley = painter.layout_job(job);
                                        let msg_h = msg_galley.size().y;
                                        painter.galley(
                                            egui::Pos2::new(text_left, cy - msg_h * 0.5),
                                            msg_galley,
                                            body_col,
                                        );

                                        if resp.double_clicked() {
                                            if let Some(aid) = e.app_id {
                                                let now_i = now_sec as i64;
                                                open_detail_req =
                                                    Some((aid, now_i - 86_400, now_i));
                                            }
                                        } else if resp.clicked() {
                                            toggle_expand_id = Some(e.id);
                                        }

                                        // 5. Expandable inline detail drawer
                                        if is_expanded {
                                            egui::Frame::none()
                                                .fill(row_expanded_bg)
                                                .inner_margin(egui::Margin {
                                                    left: 72.0,
                                                    right: 20.0,
                                                    top: 6.0,
                                                    bottom: 12.0,
                                                })
                                                .show(ui, |ui| {
                                                    ui.set_min_width((card_w - 92.0).max(160.0));
                                                    ui.horizontal(|ui| {
                                                        ui.vertical(|ui| {
                                                            ui.spacing_mut().item_spacing.y = 3.0;
                                                            if let Some(ref p) = parsed.path {
                                                                ui.horizontal(|ui| {
                                                                    ui.label(
                                                                        egui::RichText::new("Path:")
                                                                            .size(11.5)
                                                                            .color(t.dim),
                                                                    );
                                                                    ui.add(
                                                                        egui::Label::new(
                                                                            egui::RichText::new(p)
                                                                                .size(11.5)
                                                                                .color(strong_col),
                                                                        )
                                                                        .truncate(),
                                                                    );
                                                                });
                                                            }
                                                            ui.horizontal(|ui| {
                                                                if let Some(ref v) = parsed.version {
                                                                    ui.label(
                                                                        egui::RichText::new(format!(
                                                                            "Version: {}",
                                                                            v
                                                                        ))
                                                                        .size(11.5)
                                                                        .color(body_col),
                                                                    );
                                                                    ui.add_space(12.0);
                                                                }
                                                                if let Some(ref pub_s) = parsed.publisher {
                                                                    ui.label(
                                                                        egui::RichText::new(format!(
                                                                            "Publisher: {}",
                                                                            pub_s
                                                                        ))
                                                                        .size(11.5)
                                                                        .color(body_col),
                                                                    );
                                                                    ui.add_space(12.0);
                                                                }
                                                                if let Some(ref ex) = parsed.extra {
                                                                    ui.label(
                                                                        egui::RichText::new(ex)
                                                                            .size(11.5)
                                                                            .color(body_col),
                                                                    );
                                                                    ui.add_space(12.0);
                                                                }
                                                                ui.label(
                                                                    egui::RichText::new(
                                                                        alert_full_time_str(e.ts),
                                                                    )
                                                                    .size(11.0)
                                                                    .color(t.dim),
                                                                );
                                                            });
                                                        });
                                                        if let Some(aid) = e.app_id {
                                                            let is_muted = snap.muted_apps.contains(&aid);
                                                            ui.with_layout(
                                                                egui::Layout::right_to_left(
                                                                    egui::Align::Center,
                                                                ),
                                                                |ui| {
                                                                    if ui
                                                                        .button("App Details")
                                                                        .clicked()
                                                                    {
                                                                        let now_i = now_sec as i64;
                                                                        open_detail_req = Some((
                                                                            aid,
                                                                            now_i - 86_400,
                                                                            now_i,
                                                                        ));
                                                                    }
                                                                    ui.add_space(6.0);
                                                                    let mute_lbl = if is_muted {
                                                                        "Unmute alerts"
                                                                    } else {
                                                                        "Mute alerts"
                                                                    };
                                                                    if ui.button(mute_lbl).clicked() {
                                                                        let _ = self.tx.send(UiMsg::SetAppMuted(aid, !is_muted));
                                                                    }
                                                                },
                                                            );
                                                        }
                                                    });
                                                });
                                        }
                                    }
                                });
                        }

                        if let Some(eid) = toggle_expand_id {
                            if self.alert_expanded == Some(eid) {
                                self.alert_expanded = None;
                            } else {
                                self.alert_expanded = Some(eid);
                            }
                        }
                        if let Some((aid, f, tt)) = open_detail_req {
                            self.detail_tab = 0;
                            let _ = self.tx.send(UiMsg::AppDetail(Some((aid, f, tt))));
                        }

                        ui.add_space(18.0);
                    });
            });

        // ---- Floating Filter Dropdown Menu (Severity & Alert Type with counts) ----
        if self.alert_filter_open {
            let menu_bg = if self.theme_kind == ThemeKind::Elite {
                egui::Color32::from_rgb(36, 44, 68)
            } else {
                t.card
            };
            let menu_hover = if dark {
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 16)
            } else {
                egui::Color32::from_rgba_unmultiplied(15, 23, 42, 12)
            };
            let area_resp = egui::Area::new(egui::Id::new("alerts-filter-menu"))
                .order(egui::Order::Foreground)
                .fixed_pos(egui::Pos2::new(
                    filter_btn_rect.left(),
                    filter_btn_rect.bottom() + 6.0,
                ))
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(menu_bg)
                        .rounding(8.0)
                        .stroke(egui::Stroke::new(1.0_f32, t.border))
                        .inner_margin(egui::Margin::symmetric(0.0, 6.0))
                        .show(ui, |ui| {
                            ui.set_min_width(236.0);
                            ui.set_max_width(236.0);
                            ui.spacing_mut().item_spacing.y = 0.0;

                            let mut draw_item =
                                |ui: &mut egui::Ui,
                                 filter: AlertFilter,
                                 count: usize,
                                 cur: &mut AlertFilter,
                                 open: &mut bool| {
                                    let selected = *cur == filter;
                                    let (rect, resp) = ui.allocate_exact_size(
                                        egui::vec2(236.0, 30.0),
                                        egui::Sense::click(),
                                    );
                                    if resp.hovered() {
                                        ui.painter().rect_filled(rect, 0.0, menu_hover);
                                    }
                                    let p = ui.painter();
                                    let cy = rect.center().y;
                                    if selected {
                                        draw_checkmark(
                                            p,
                                            egui::Pos2::new(rect.left() + 14.0, cy),
                                            t.dim,
                                        );
                                    }
                                    let lbl = p.layout_no_wrap(
                                        filter.label().to_string(),
                                        egui::FontId::proportional(12.2),
                                        if selected { strong_col } else { body_col },
                                    );
                                    p.galley(
                                        egui::Pos2::new(rect.left() + 30.0, cy - lbl.size().y * 0.5),
                                        lbl,
                                        strong_col,
                                    );
                                    let cnt = p.layout_no_wrap(
                                        count.to_string(),
                                        egui::FontId::proportional(11.5),
                                        t.dim,
                                    );
                                    p.galley(
                                        egui::Pos2::new(
                                            rect.right() - 14.0 - cnt.size().x,
                                            cy - cnt.size().y * 0.5,
                                        ),
                                        cnt,
                                        t.dim,
                                    );
                                    if resp.clicked() {
                                        *cur = filter;
                                        *open = false;
                                    }
                                };

                            let draw_sep = |ui: &mut egui::Ui| {
                                ui.add_space(4.0);
                                let (r, _) = ui.allocate_exact_size(
                                    egui::vec2(236.0, 1.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().rect_filled(r, 0.0, divider_col);
                                ui.add_space(6.0);
                            };

                            let draw_hdr = |ui: &mut egui::Ui, title: &str| {
                                let (r, _) = ui.allocate_exact_size(
                                    egui::vec2(236.0, 22.0),
                                    egui::Sense::hover(),
                                );
                                let g = ui.painter().layout_no_wrap(
                                    title.to_string(),
                                    egui::FontId::proportional(11.0),
                                    t.dim,
                                );
                                ui.painter().galley(
                                    egui::Pos2::new(r.left() + 30.0, r.center().y - g.size().y * 0.5),
                                    g,
                                    t.dim,
                                );
                            };

                            draw_item(
                                ui,
                                AlertFilter::All,
                                cnt_all,
                                &mut self.alert_filter,
                                &mut self.alert_filter_open,
                            );
                            draw_sep(ui);
                            draw_hdr(ui, "Filter by severity");
                            draw_item(
                                ui,
                                AlertFilter::Important,
                                cnt_important,
                                &mut self.alert_filter,
                                &mut self.alert_filter_open,
                            );
                            draw_item(
                                ui,
                                AlertFilter::Logs,
                                cnt_logs,
                                &mut self.alert_filter,
                                &mut self.alert_filter_open,
                            );
                            draw_sep(ui);
                            draw_hdr(ui, "Filter by alert type");
                            draw_item(
                                ui,
                                AlertFilter::FirstActivity,
                                cnt_first,
                                &mut self.alert_filter,
                                &mut self.alert_filter_open,
                            );
                            draw_item(
                                ui,
                                AlertFilter::AppInfo,
                                cnt_appinfo,
                                &mut self.alert_filter,
                                &mut self.alert_filter_open,
                            );
                            draw_item(
                                ui,
                                AlertFilter::Quota,
                                cnt_quota,
                                &mut self.alert_filter,
                                &mut self.alert_filter_open,
                            );
                        });
                });

            if !just_opened_filter {
                let clicked_out = ctx.input(|i| i.pointer.primary_pressed())
                    && ctx
                        .input(|i| i.pointer.interact_pos())
                        .map(|p| {
                            !area_resp.response.rect.contains(p) && !filter_btn_rect.contains(p)
                        })
                        .unwrap_or(false);
                if clicked_out {
                    self.alert_filter_open = false;
                }
            }
        }

        // ---- Floating Time Range Dropdown Menu (All Time / Day / Week / Month) ----
        if self.alert_range_open {
            let menu_bg = if self.theme_kind == ThemeKind::Elite {
                egui::Color32::from_rgb(36, 44, 68)
            } else {
                t.card
            };
            let menu_hover = if dark {
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 16)
            } else {
                egui::Color32::from_rgba_unmultiplied(15, 23, 42, 12)
            };
            let area_resp = egui::Area::new(egui::Id::new("alerts-range-menu"))
                .order(egui::Order::Foreground)
                .fixed_pos(egui::Pos2::new(
                    range_btn_rect.left(),
                    range_btn_rect.bottom() + 6.0,
                ))
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(menu_bg)
                        .rounding(8.0)
                        .stroke(egui::Stroke::new(1.0_f32, t.border))
                        .inner_margin(egui::Margin::symmetric(0.0, 6.0))
                        .show(ui, |ui| {
                            ui.set_min_width(172.0);
                            ui.set_max_width(172.0);
                            ui.spacing_mut().item_spacing.y = 0.0;

                            let mut draw_rng =
                                |ui: &mut egui::Ui,
                                 rng: AlertRange,
                                 show_cal: bool,
                                 cur: &mut AlertRange,
                                 open: &mut bool| {
                                    let selected = *cur == rng;
                                    let (rect, resp) = ui.allocate_exact_size(
                                        egui::vec2(172.0, 32.0),
                                        egui::Sense::click(),
                                    );
                                    if resp.hovered() {
                                        ui.painter().rect_filled(rect, 0.0, menu_hover);
                                    }
                                    let p = ui.painter();
                                    let cy = rect.center().y;
                                    if selected {
                                        draw_checkmark(
                                            p,
                                            egui::Pos2::new(rect.left() + 14.0, cy),
                                            t.dim,
                                        );
                                    }
                                    let lbl = p.layout_no_wrap(
                                        rng.label().to_string(),
                                        egui::FontId::proportional(12.2),
                                        if selected { strong_col } else { body_col },
                                    );
                                    p.galley(
                                        egui::Pos2::new(rect.left() + 32.0, cy - lbl.size().y * 0.5),
                                        lbl,
                                        strong_col,
                                    );
                                    if show_cal {
                                        let cal_rect = egui::Rect::from_center_size(
                                            egui::Pos2::new(rect.right() - 18.0, cy),
                                            egui::vec2(12.0, 12.0),
                                        );
                                        draw_calendar_mini_icon(p, cal_rect, t.dim);
                                    }
                                    if resp.clicked() {
                                        *cur = rng;
                                        *open = false;
                                    }
                                };

                            draw_rng(
                                ui,
                                AlertRange::AllTime,
                                false,
                                &mut self.alert_range,
                                &mut self.alert_range_open,
                            );
                            ui.add_space(4.0);
                            let (sr, _) = ui.allocate_exact_size(
                                egui::vec2(172.0, 1.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().rect_filled(sr, 0.0, divider_col);
                            ui.add_space(4.0);
                            draw_rng(
                                ui,
                                AlertRange::Day,
                                true,
                                &mut self.alert_range,
                                &mut self.alert_range_open,
                            );
                            draw_rng(
                                ui,
                                AlertRange::Week,
                                true,
                                &mut self.alert_range,
                                &mut self.alert_range_open,
                            );
                            draw_rng(
                                ui,
                                AlertRange::Month,
                                true,
                                &mut self.alert_range,
                                &mut self.alert_range_open,
                            );
                        });
                });

            if !just_opened_range {
                let clicked_out = ctx.input(|i| i.pointer.primary_pressed())
                    && ctx
                        .input(|i| i.pointer.interact_pos())
                        .map(|p| {
                            !area_resp.response.rect.contains(p) && !range_btn_rect.contains(p)
                        })
                        .unwrap_or(false);
                if clicked_out {
                    self.alert_range_open = false;
                }
            }
        }
    }
}

struct ParsedAlert {
    app_display: String,
    segments: Vec<(String, bool)>,
    plain: String,
    path: Option<String>,
    version: Option<String>,
    publisher: Option<String>,
    extra: Option<String>,
}

fn alert_is_log(e: &EventRow) -> bool {
    if e.kind != 1 {
        return false;
    }
    if let Some(ref name) = e.app_name {
        if PacketlyApp::is_pseudo_app(name) {
            return true;
        }
    }
    if let Ok(d) = serde_json::from_str::<serde_json::Value>(&e.data) {
        if let Some(p) = d["path"].as_str() {
            if PacketlyApp::is_pseudo_app(p) {
                return true;
            }
        }
        if let Some(n) = d["name"].as_str() {
            if PacketlyApp::is_pseudo_app(n) {
                return true;
            }
        }
    }
    false
}

fn alert_category(kind: i64) -> &'static str {
    match kind {
        1 => "First network activity",
        2 | 3 | 4 => "Quota monitor",
        5 | 6 | 7 => "Application info monitor",
        _ => "System monitor",
    }
}

fn alert_matches_filter(e: &EventRow, filter: AlertFilter) -> bool {
    match filter {
        AlertFilter::All => true,
        AlertFilter::Important => !alert_is_log(e),
        AlertFilter::Logs => alert_is_log(e),
        AlertFilter::FirstActivity => e.kind == 1,
        AlertFilter::AppInfo => matches!(e.kind, 5 | 6 | 7),
        AlertFilter::Quota => matches!(e.kind, 2 | 3 | 4),
    }
}

fn parse_alert(e: &EventRow) -> ParsedAlert {
    let d = serde_json::from_str::<serde_json::Value>(&e.data).unwrap_or(serde_json::Value::Null);
    let path = d["path"].as_str().map(|s| s.to_string());
    let publisher = d["publisher"]
        .as_str()
        .or_else(|| d["newPublisher"].as_str())
        .map(|s| s.to_string());
    let version = d["newVersion"]
        .as_str()
        .or_else(|| d["version"].as_str())
        .map(|s| s.to_string());
    let raw_display = e
        .app_name
        .clone()
        .or_else(|| d["name"].as_str().map(|s| s.to_string()))
        .unwrap_or_else(|| {
            if matches!(e.kind, 2 | 3 | 4) {
                "All apps".to_string()
            } else {
                "Background Traffic".to_string()
            }
        });
    let app_display = clean_app_display(&raw_display);

    let mut extra: Option<String> = None;
    let segments: Vec<(String, bool)> = match e.kind {
        1 => vec![
            (app_display.clone(), true),
            (" accessed the network for the first time.".to_string(), false),
        ],
        2 | 3 | 4 => {
            let pct = match e.kind {
                2 => 75,
                3 => 90,
                _ => 100,
            };
            let used = d["used"].as_f64().unwrap_or(0.0);
            let limit = d["limit"].as_f64().unwrap_or(0.0);
            let period = d["period"].as_str().unwrap_or("daily").to_string();
            extra = Some(format!("Usage: {} / {}", fmt_b(used), fmt_b(limit)));
            vec![
                (app_display.clone(), true),
                (" reached ".to_string(), false),
                (format!("{}%", pct), true),
                (" of its ".to_string(), false),
                (period, true),
                (" quota (".to_string(), false),
                (fmt_b(used), true),
                (" / ".to_string(), false),
                (fmt_b(limit), true),
                (").".to_string(), false),
            ]
        }
        5 => {
            let old_v = d["oldVersion"].as_str().unwrap_or("unknown").to_string();
            let new_v = d["newVersion"].as_str().unwrap_or("unknown").to_string();
            vec![
                (app_display.clone(), true),
                (" version changed from ".to_string(), false),
                (old_v, true),
                (" to ".to_string(), false),
                (new_v, true),
                (".".to_string(), false),
            ]
        }
        6 => {
            if let (Some(os), Some(ns)) = (d["oldSize"].as_f64(), d["newSize"].as_f64()) {
                extra = Some(format!("Binary size: {} -> {}", fmt_b(os), fmt_b(ns)));
            }
            vec![
                (app_display.clone(), true),
                (" executable changed.".to_string(), false),
            ]
        }
        7 => {
            let old_p = d["oldPublisher"].as_str().unwrap_or("unknown").to_string();
            let new_p = d["newPublisher"].as_str().unwrap_or("unknown").to_string();
            vec![
                (app_display.clone(), true),
                (" publisher changed from ".to_string(), false),
                (old_p, true),
                (" to ".to_string(), false),
                (new_p, true),
                (".".to_string(), false),
            ]
        }
        _ => vec![(app_display.clone(), true), (" alert.".to_string(), false)],
    };

    let plain: String = segments.iter().map(|(s, _)| s.as_str()).collect();
    ParsedAlert {
        app_display,
        segments,
        plain,
        path,
        version,
        publisher,
        extra,
    }
}

fn alert_date_heading(ts: f64, today: chrono::NaiveDate) -> (chrono::NaiveDate, String) {
    use chrono::{Datelike, TimeZone};
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let dt = chrono::Local
        .timestamp_opt(ts as i64, 0)
        .single()
        .unwrap_or_else(chrono::Local::now);
    let d = dt.date_naive();
    let label = if d == today {
        "Today".to_string()
    } else if today.signed_duration_since(d).num_days() == 1 {
        "Yesterday".to_string()
    } else {
        let m = MONTHS[(d.month().saturating_sub(1) as usize).min(11)];
        format!("{} {}, {}", m, d.day(), d.year())
    };
    (d, label)
}

fn alert_clock_str(ts: f64) -> String {
    use chrono::{TimeZone, Timelike};
    let dt = chrono::Local
        .timestamp_opt(ts as i64, 0)
        .single()
        .unwrap_or_else(chrono::Local::now);
    let (pm, h12) = dt.hour12();
    format!("{}:{:02} {}", h12, dt.minute(), if pm { "pm" } else { "am" })
}

fn alert_full_time_str(ts: f64) -> String {
    use chrono::{Datelike, TimeZone};
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let dt = chrono::Local
        .timestamp_opt(ts as i64, 0)
        .single()
        .unwrap_or_else(chrono::Local::now);
    let m = MONTHS[(dt.month().saturating_sub(1) as usize).min(11)];
    format!("{} {}, {} · {}", m, dt.day(), dt.year(), alert_clock_str(ts))
}

fn draw_alert_badge(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    kind: i64,
    is_log: bool,
    unread: bool,
    t: &Theme,
) {
    // Unread coral-red dot at top-left outside the badge (matches reference)
    if unread {
        painter.circle_filled(
            egui::Pos2::new(center.x - radius - 4.0, center.y - radius - 2.0),
            3.0,
            egui::Color32::from_rgb(239, 68, 68),
        );
    }

    let bg = match kind {
        5 | 6 | 7 => egui::Color32::from_rgb(245, 166, 35), // golden amber info
        1 if !is_log => egui::Color32::from_rgb(56, 178, 240), // bright cyan-blue first activity
        1 => egui::Color32::from_rgb(78, 92, 118),          // muted slate for logs
        2 | 3 => egui::Color32::from_rgb(245, 158, 11),     // amber quota warning
        4 => t.danger,                                       // red quota limit hit
        _ => t.accent,
    };
    painter.circle_filled(center, radius, bg);

    let fg = egui::Color32::WHITE;
    match kind {
        5 | 6 | 7 => {
            // Crisp vector "i"
            painter.circle_filled(egui::Pos2::new(center.x, center.y - 4.8), 1.65, fg);
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::Pos2::new(center.x - 1.45, center.y - 1.5),
                    egui::Pos2::new(center.x + 1.45, center.y + 6.2),
                ),
                1.2,
                fg,
            );
        }
        1 => {
            // Crisp vector network-pulse / globe icon
            painter.circle_stroke(center, 5.8, egui::Stroke::new(1.4_f32, fg));
            painter.line_segment(
                [
                    egui::Pos2::new(center.x - 5.6, center.y),
                    egui::Pos2::new(center.x + 5.6, center.y),
                ],
                egui::Stroke::new(1.2_f32, fg),
            );
            painter.line_segment(
                [
                    egui::Pos2::new(center.x, center.y - 5.6),
                    egui::Pos2::new(center.x, center.y + 5.6),
                ],
                egui::Stroke::new(1.2_f32, fg),
            );
        }
        2 | 3 | 4 => {
            // Crisp vector "!"
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::Pos2::new(center.x - 1.45, center.y - 6.2),
                    egui::Pos2::new(center.x + 1.45, center.y + 1.8),
                ),
                1.2,
                fg,
            );
            painter.circle_filled(egui::Pos2::new(center.x, center.y + 5.0), 1.65, fg);
        }
        _ => {
            painter.circle_filled(center, 2.5, fg);
        }
    }
}

enum AppIconKind {
    Texture(egui::TextureHandle),
    Unidentified,
    MissingExe,
}

fn paint_resolved_app_icon(
    painter: &egui::Painter,
    slot: egui::Rect,
    icon: &AppIconKind,
    dark: bool,
) {
    match icon {
        AppIconKind::Texture(tex) => paint_icon_fit(painter, tex, slot),
        AppIconKind::Unidentified => draw_unidentified_proc_icon(painter, slot, dark),
        AppIconKind::MissingExe => draw_no_icon_app(painter, slot, dark),
    }
}

/// Distinct, polished icon for unidentified / domain-grouped system traffic:
/// indigo-violet rounded badge with a luminous 3-node network constellation.
fn draw_unidentified_proc_icon(painter: &egui::Painter, slot: egui::Rect, dark: bool) {
    let s = slot.width().min(slot.height());
    let r = egui::Rect::from_center_size(slot.center(), egui::vec2(s, s));
    let rounding = (s * 0.24).clamp(3.0, 6.0);
    let (bg, border, ring, spoke, node, core) = if dark {
        (
            egui::Color32::from_rgb(44, 34, 76),
            egui::Color32::from_rgb(132, 102, 232),
            srgb_alpha(egui::Color32::from_rgb(167, 139, 250), 0.24),
            egui::Color32::from_rgb(167, 139, 250),
            egui::Color32::from_rgb(196, 181, 253),
            egui::Color32::from_rgb(237, 233, 254),
        )
    } else {
        (
            egui::Color32::from_rgb(237, 233, 254),
            egui::Color32::from_rgb(124, 58, 237),
            srgb_alpha(egui::Color32::from_rgb(124, 58, 237), 0.20),
            egui::Color32::from_rgb(124, 58, 237),
            egui::Color32::from_rgb(109, 40, 217),
            egui::Color32::from_rgb(91, 33, 182),
        )
    };
    painter.rect_filled(r, rounding, bg);
    painter.rect_stroke(r, rounding, egui::Stroke::new(1.0_f32, border));

    let c = r.center();
    let rad = s * 0.28;
    painter.circle_stroke(c, rad, egui::Stroke::new(0.8_f32, ring));

    // Three satellite endpoints (top, bottom-left, bottom-right)
    let pts = [
        egui::Pos2::new(c.x, c.y - rad),
        egui::Pos2::new(c.x - rad * 0.88, c.y + rad * 0.56),
        egui::Pos2::new(c.x + rad * 0.88, c.y + rad * 0.56),
    ];
    for p in pts {
        painter.line_segment([c, p], egui::Stroke::new((s * 0.075).max(1.0), spoke));
        painter.circle_filled(p, (s * 0.105).max(1.5), node);
    }
    painter.circle_filled(c, (s * 0.145).max(2.1), core);
}

/// Distinct, polished icon for real executables that lack an embedded icon:
/// sleek ocean-cyan application window tile with a titlebar, status dots, and
/// crisp terminal/code chevron glyph (`>_`) inside.
fn draw_no_icon_app(painter: &egui::Painter, slot: egui::Rect, dark: bool) {
    let s = slot.width().min(slot.height());
    let r = egui::Rect::from_center_size(slot.center(), egui::vec2(s, s * 0.90));
    let rounding = (s * 0.20).clamp(2.5, 5.0);
    let (body, title, border, glyph, dot_a, dot_b) = if dark {
        (
            egui::Color32::from_rgb(18, 42, 62),
            egui::Color32::from_rgb(42, 134, 206),
            egui::Color32::from_rgb(56, 178, 240),
            egui::Color32::from_rgb(148, 224, 255),
            egui::Color32::from_rgb(198, 240, 255),
            egui::Color32::from_rgb(125, 211, 252),
        )
    } else {
        (
            egui::Color32::from_rgb(224, 242, 254),
            egui::Color32::from_rgb(2, 132, 199),
            egui::Color32::from_rgb(14, 116, 176),
            egui::Color32::from_rgb(3, 105, 161),
            egui::Color32::from_rgb(224, 242, 254),
            egui::Color32::from_rgb(186, 230, 253),
        )
    };
    painter.rect_filled(r, rounding, body);

    let bar_h = (r.height() * 0.30).max(3.6);
    let bar = egui::Rect::from_min_max(r.min, egui::Pos2::new(r.max.x, r.min.y + bar_h));
    painter.rect_filled(
        bar,
        egui::Rounding {
            nw: rounding,
            ne: rounding,
            sw: 0.0,
            se: 0.0,
        },
        title,
    );
    // Tiny window-bar indicator dots
    let dot_r = (s * 0.055).max(0.9);
    let dot_y = bar.center().y;
    painter.circle_filled(egui::Pos2::new(r.left() + s * 0.19, dot_y), dot_r, dot_a);
    painter.circle_filled(egui::Pos2::new(r.left() + s * 0.34, dot_y), dot_r, dot_b);

    // Crisp `>_` executable prompt glyph in the window body
    let body_top = r.min.y + bar_h;
    let body_cy = (body_top + r.max.y) * 0.5 + 0.3;
    let stroke = egui::Stroke::new((s * 0.085).max(1.15), glyph);
    let chev_l = r.left() + s * 0.22;
    let chev_r = r.left() + s * 0.43;
    let chev_dy = r.height() * 0.14;
    painter.line_segment(
        [
            egui::Pos2::new(chev_l, body_cy - chev_dy),
            egui::Pos2::new(chev_r, body_cy),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::Pos2::new(chev_r, body_cy),
            egui::Pos2::new(chev_l, body_cy + chev_dy),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::Pos2::new(r.left() + s * 0.52, body_cy + chev_dy),
            egui::Pos2::new(r.right() - s * 0.20, body_cy + chev_dy),
        ],
        stroke,
    );

    painter.rect_stroke(r, rounding, egui::Stroke::new(0.95_f32, border));
}

fn draw_calendar_mini_icon(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let r = egui::Rect::from_min_max(
        egui::Pos2::new(rect.left(), rect.top() + 1.5),
        rect.max,
    );
    painter.rect_stroke(r, 1.5, egui::Stroke::new(1.0_f32, color));
    painter.line_segment(
        [
            egui::Pos2::new(r.left(), r.top() + 3.2),
            egui::Pos2::new(r.right(), r.top() + 3.2),
        ],
        egui::Stroke::new(1.0_f32, color),
    );
    for dx in [3.2_f32, r.width() - 3.2] {
        painter.line_segment(
            [
                egui::Pos2::new(r.left() + dx, rect.top()),
                egui::Pos2::new(r.left() + dx, r.top() + 2.0),
            ],
            egui::Stroke::new(1.1_f32, color),
        );
    }
}

fn draw_arrow_v(painter: &egui::Painter, center: egui::Pos2, down: bool, color: egui::Color32) {
    let s = egui::Stroke::new(1.6_f32, color);
    let half_h = 5.0_f32;
    let tip_y = if down { center.y + half_h } else { center.y - half_h };
    let tail_y = if down { center.y - half_h } else { center.y + half_h };
    let wing_dy = if down { -3.5_f32 } else { 3.5_f32 };
    painter.line_segment([egui::Pos2::new(center.x, tail_y), egui::Pos2::new(center.x, tip_y)], s);
    painter.line_segment(
        [egui::Pos2::new(center.x - 3.2, tip_y + wing_dy), egui::Pos2::new(center.x, tip_y)],
        s,
    );
    painter.line_segment(
        [egui::Pos2::new(center.x + 3.2, tip_y + wing_dy), egui::Pos2::new(center.x, tip_y)],
        s,
    );
}

fn draw_bell_plus_icon(painter: &egui::Painter, center: egui::Pos2, color: egui::Color32) {
    let s = egui::Stroke::new(1.1_f32, color);
    let brim_y = center.y + 3.0;
    let dome = [
        egui::Pos2::new(center.x - 4.2, brim_y),
        egui::Pos2::new(center.x - 3.2, center.y - 1.2),
        egui::Pos2::new(center.x - 1.8, center.y - 3.8),
        egui::Pos2::new(center.x, center.y - 4.4),
        egui::Pos2::new(center.x + 1.8, center.y - 3.8),
        egui::Pos2::new(center.x + 3.2, center.y - 1.2),
        egui::Pos2::new(center.x + 4.2, brim_y),
    ];
    painter.add(egui::Shape::line(dome.to_vec(), s));
    painter.line_segment(
        [egui::Pos2::new(center.x - 5.2, brim_y), egui::Pos2::new(center.x + 5.2, brim_y)],
        s,
    );
    painter.circle_filled(egui::Pos2::new(center.x, brim_y + 1.8), 1.1_f32, color);
    // Tiny '+' at top-right shoulder
    let px = center.x + 5.2;
    let py = center.y - 3.5;
    painter.line_segment([egui::Pos2::new(px - 1.8, py), egui::Pos2::new(px + 1.8, py)], s);
    painter.line_segment([egui::Pos2::new(px, py - 1.8), egui::Pos2::new(px, py + 1.8)], s);
}

fn draw_search_icon(painter: &egui::Painter, center: egui::Pos2, color: egui::Color32) {
    let c = egui::Pos2::new(center.x - 1.5, center.y - 1.5);
    painter.circle_stroke(c, 4.2, egui::Stroke::new(1.3_f32, color));
    painter.line_segment(
        [
            egui::Pos2::new(c.x + 3.0, c.y + 3.0),
            egui::Pos2::new(c.x + 6.2, c.y + 6.2),
        ],
        egui::Stroke::new(1.4_f32, color),
    );
}

fn draw_chevron_down(painter: &egui::Painter, center: egui::Pos2, color: egui::Color32) {
    let s = egui::Stroke::new(1.3_f32, color);
    painter.line_segment(
        [
            egui::Pos2::new(center.x - 3.5, center.y - 1.5),
            egui::Pos2::new(center.x, center.y + 2.0),
        ],
        s,
    );
    painter.line_segment(
        [
            egui::Pos2::new(center.x, center.y + 2.0),
            egui::Pos2::new(center.x + 3.5, center.y - 1.5),
        ],
        s,
    );
}

fn draw_checkmark(painter: &egui::Painter, center: egui::Pos2, color: egui::Color32) {
    let s = egui::Stroke::new(1.5_f32, color);
    painter.line_segment(
        [
            egui::Pos2::new(center.x - 4.0, center.y),
            egui::Pos2::new(center.x - 1.0, center.y + 3.2),
        ],
        s,
    );
    painter.line_segment(
        [
            egui::Pos2::new(center.x - 1.0, center.y + 3.2),
            egui::Pos2::new(center.x + 4.5, center.y - 3.2),
        ],
        s,
    );
}

fn prefs_file() -> std::path::PathBuf {
    let dir = std::path::Path::new(
        &std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".to_string()),
    )
    .join("Packetly");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("ui-prefs.txt")
}



impl eframe::App for PacketlyApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.settings_open {
                self.settings_open = false;
            } else if self.alert_filter_open || self.alert_range_open {
                self.alert_filter_open = false;
                self.alert_range_open = false;
            } else if self.show_custom || self.show_scale {
                self.show_custom = false;
                self.show_scale = false;
            } else {
                let (has_detail, has_sel) = {
                    let s = self.snap.lock().unwrap();
                    (s.app_detail.is_some(), s.sel.is_some())
                };
                if has_detail {
                    let _ = self.tx.send(UiMsg::AppDetail(None));
                } else if has_sel {
                    let _ = self.tx.send(UiMsg::Selection(None));
                } else if self.is_scrub_zoomed() {
                    self.scrub_lo = 0.0;
                    self.scrub_hi = 1.0;
                    self.scrub_drag = ScrubDrag::None;
                    let _ = self.tx.send(UiMsg::ScrubRange(None));
                }
            }
        }
        let t = self.theme();
        Self::apply_visuals(ctx, &t);
        self.advance_live_anim(ctx, &t);
        self.nav(ctx);
        match self.tab {
            Tab::Graph => {
                self.range_bar(ctx);
                self.summary_bar(ctx);
                self.graph_tab(ctx);
            }
            Tab::Traffic => {
                self.range_bar(ctx);
                self.summary_bar(ctx);
                self.traffic_tab(ctx);
            }
            Tab::Usage => {
                self.range_bar(ctx);
                self.usage_tab(ctx);
            }
            Tab::Alerts => self.alerts_tab(ctx),
        }
        self.app_detail_popup(ctx);
        self.settings_dialog(ctx);
    }


}

impl PacketlyApp {
    fn advance_live_anim(&mut self, ctx: &egui::Context, t: &Theme) {
        if !matches!(self.tab, Tab::Graph | Tab::Traffic) {
            return;
        }
        let snap = self.snap.lock().unwrap().clone();
        let Some(ref tr) = snap.traffic else {
            return;
        };
        let ver = traffic_ver(tr);
        let (p, rendered, target_k) = {
            let mut cache = self.cache.lock().unwrap();
            if ver != cache.version || cache.theme != self.theme_kind {
                let pv = pivot(tr, t.in_c, t.out_c);
                cache.version = ver;
                cache.theme = self.theme_kind;
                cache.pivot = if pv.series.is_empty() {
                    None
                } else {
                    Some(Arc::new(pv))
                };
                cache.rendered = None;
            }
            let Some(pv) = cache.pivot.clone() else {
                return;
            };
            let r = if pv.bucket <= 1.5 { 2usize } else { 1usize };
            let stale = cache
                .rendered
                .as_ref()
                .map_or(true, |rd| rd.ver != ver || rd.r != r);
            if stale {
                let series_pts: Vec<Vec<[f64; 2]>> = pv
                    .series
                    .iter()
                    .map(|s| {
                        let pass1 = moving_avg(&s.points, r);
                        let pass2 = moving_avg(&pass1, 1);
                        let pass3 = moving_avg(&pass2, 1);
                        smooth(&pass3, 1400)
                    })
                    .collect();
                let tail_cut = if pv.bucket <= 1.5 && pv.n > 6 {
                    pv.x1 - 2.0
                } else {
                    f64::INFINITY
                };
                let mut rendered_max = 0.0_f64;
                for pts in &series_pts {
                    for pt in pts {
                        if pt[0] <= tail_cut {
                            rendered_max = rendered_max.max(pt[1]);
                        }
                    }
                }
                let tk = if rendered_max > 0.0 && pv.y_max > 0.0 {
                    pv.y_max / rendered_max
                } else {
                    1.0
                };
                cache.rendered = Some(Rendered {
                    ver,
                    r,
                    target_k: tk,
                    series: Arc::new(series_pts),
                });
            }
            let rd = cache.rendered.as_ref().unwrap();
            (pv.clone(), rd.series.clone(), rd.target_k)
        };
        let _ = rendered;

        let target_y_top = if self.auto_scale {
            compute_y_axis_top(p.y_max, self.speed_unit, 4)
        } else {
            self.scale_cap
        };

        let now_inst = std::time::Instant::now();
        let dt = self
            .anim_last
            .map(|prev| now_inst.duration_since(prev).as_secs_f64().clamp(0.0, 0.05))
            .unwrap_or(0.0);
        self.anim_last = Some(now_inst);

        let sel_key = self.sel.query();
        let is_live_5m = matches!(self.sel, RangeSel::Preset(Range::M5));
        let is_custom = matches!(self.sel, RangeSel::Custom(_, _));
        let is_paused = snap.sel.is_some()
            || self.sel_drag.is_some()
            || (self.tab == Tab::Graph
                && (self.is_scrub_zoomed() || self.scrub_drag != ScrubDrag::None));
        let span_full = (p.x1 - p.x0).max(p.bucket);

        let mut wall_now = self.clock_unix0 + self.clock_inst0.elapsed().as_secs_f64();
        if is_live_5m && (wall_now - p.x1).abs() > 8.0 {
            self.clock_unix0 = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs_f64())
                .unwrap_or(p.x1);
            self.clock_inst0 = now_inst;
            wall_now = self.clock_unix0;
        }

        let vp = compute_live_viewport(p.x0, p.x1, p.bucket, is_live_5m, wall_now);
        let min_x1 = (p.x0 + p.bucket).min(vp.live_ceil);
        let range_changed = sel_key != self.anim_sel_key
            || self.anim_x1 < p.x0
            || self.anim_x1 > p.x1 + p.bucket * 4.0;

        let mut need_repaint = false;
        if range_changed {
            self.anim_sel_key = sel_key;
            self.scrub_lo = 0.0;
            self.scrub_hi = 1.0;
            self.scrub_drag = ScrubDrag::None;
            self.anim_x1 = if is_live_5m && span_full > 20.0 {
                vp.x1
            } else {
                p.x1
            };
            self.anim_y_top = target_y_top;
            self.anim_k = target_k;
        } else if !is_paused {
            if is_live_5m && span_full > 20.0 {
                self.anim_x1 = vp.x1;
                need_repaint = true;
            } else if !is_custom {
                let diff_x = p.x1 - self.anim_x1;
                if diff_x.abs() > 0.05 {
                    let ease = 1.0 - (-dt * 5.0).exp();
                    self.anim_x1 += diff_x * ease;
                    need_repaint = true;
                } else {
                    self.anim_x1 = p.x1;
                }
            } else {
                self.anim_x1 = p.x1;
            }

            let ease_y = 1.0 - (-dt * 4.5).exp();
            if (target_y_top - self.anim_y_top).abs() > target_y_top * 0.002 {
                self.anim_y_top += (target_y_top - self.anim_y_top) * ease_y;
                need_repaint = true;
            } else {
                self.anim_y_top = target_y_top;
            }
            if (target_k - self.anim_k).abs() > target_k.max(1.0) * 0.002 {
                self.anim_k += (target_k - self.anim_k) * ease_y;
                need_repaint = true;
            } else {
                self.anim_k = target_k;
            }
        }

        let bx1 = self.anim_x1.clamp(min_x1, vp.live_ceil);
        let bx0 = (bx1 - vp.vis_span).max(p.x0);
        self.base_x1 = bx1;
        self.base_x0 = bx0;
        if need_repaint {
            ctx.request_repaint();
        }
    }

    fn settings_dialog(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let t = self.theme();
        let snap = self.snap.lock().unwrap().clone();

        // Guarded one-shot background queries if pre-warm has not completed yet.
        // Never spawn duplicate threads per frame.
        let (need_startup, need_geoip, flags) = {
            let mut f = self.flags.lock().unwrap();
            let ns = f.startup_state.is_none() && !f.startup_pending && !f.startup_loading;
            if ns {
                f.startup_loading = true;
            }
            let ng = f.geoip_state.is_none() && !f.geoip_loading;
            if ng {
                f.geoip_loading = true;
            }
            (ns, ng, f.clone())
        };
        if need_startup {
            let flags2 = self.flags.clone();
            let ctx2 = ctx.clone();
            std::thread::spawn(move || {
                let ok = query_startup();
                let mut f = flags2.lock().unwrap();
                f.startup_state = Some(ok);
                f.startup_loading = false;
                ctx2.request_repaint();
            });
        }
        if need_geoip {
            let flags2 = self.flags.clone();
            let ctx2 = ctx.clone();
            std::thread::spawn(move || {
                let st = fetch_settings_state();
                let mut f = flags2.lock().unwrap();
                apply_settings_snapshot(&mut f, st);
                f.geoip_loading = false;
                ctx2.request_repaint();
            });
        }

        // Fixed centered position & constant dialog size prevent egui's
        // first-frame Align2::CENTER_CENTER layout jump and async-load resize flicker.
        const DLG_W: f32 = 476.0;
        const DLG_H: f32 = 524.0;
        let screen = ctx.screen_rect();
        let pos = egui::pos2(
            (screen.center().x - DLG_W * 0.5)
                .max(screen.left() + 8.0)
                .round(),
            (screen.center().y - DLG_H * 0.5)
                .max(screen.top() + 8.0)
                .round(),
        );

        egui::Area::new(egui::Id::new("settings-dialog"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .fill(t.card)
                    .rounding(8.0)
                    .inner_margin(egui::Margin::symmetric(14.0, 12.0))
                    .stroke(egui::Stroke::new(1.0_f32, t.border))
                    .show(ui, |ui| {
                        let inner_w = DLG_W - 28.0;
                        let inner_h = DLG_H - 24.0;
                        ui.set_min_size(egui::vec2(inner_w, inner_h));
                        ui.set_max_size(egui::vec2(inner_w, inner_h));

                        ui.horizontal(|ui| {
                            ui.strong(
                                egui::RichText::new("Settings").size(15.0).color(t.text),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("✕").clicked() {
                                        self.settings_open = false;
                                    }
                                },
                            );
                        });
                        ui.separator();

                        // ---- appearance ----
                        ui.weak(
                            egui::RichText::new("APPEARANCE")
                                .size(10.5)
                                .color(t.dim),
                        );
                        ui.horizontal(|ui| {
                            ui.weak("Theme:");
                            egui::ComboBox::from_id_salt("theme_kind")
                                .selected_text(self.theme_kind.label())
                                .width(196.0)
                                .show_ui(ui, |ui| {
                                    for k in ThemeKind::all() {
                                        let th_p = Theme::for_kind(k);
                                        let sel = self.theme_kind == k;
                                        let (rr, rresp) = ui.allocate_exact_size(
                                            egui::vec2(186.0, 22.0),
                                            egui::Sense::click(),
                                        );
                                        if sel {
                                            ui.painter().rect_filled(
                                                rr,
                                                4.0_f32,
                                                srgb_alpha(t.accent, 0.20),
                                            );
                                        } else if rresp.hovered() {
                                            ui.painter().rect_filled(
                                                rr,
                                                4.0_f32,
                                                srgb_alpha(t.text, 0.08),
                                            );
                                        }
                                        if rresp.hovered() {
                                            ui.ctx()
                                                .set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        let cy = rr.center().y;
                                        let sx = rr.left() + 10.0;
                                        // 3 preview swatch dots: plot_bg, download (purple), upload
                                        ui.painter().circle_filled(
                                            egui::Pos2::new(sx, cy),
                                            4.5_f32,
                                            th_p.plot_bg,
                                        );
                                        ui.painter().circle_stroke(
                                            egui::Pos2::new(sx, cy),
                                            4.5_f32,
                                            egui::Stroke::new(1.0_f32, t.dim),
                                        );
                                        ui.painter().circle_filled(
                                            egui::Pos2::new(sx + 11.0, cy),
                                            4.5_f32,
                                            th_p.in_c,
                                        );
                                        ui.painter().circle_filled(
                                            egui::Pos2::new(sx + 22.0, cy),
                                            4.5_f32,
                                            th_p.out_c,
                                        );
                                        ui.painter().text(
                                            egui::Pos2::new(sx + 32.0, cy),
                                            egui::Align2::LEFT_CENTER,
                                            k.label(),
                                            egui::FontId::proportional(12.0),
                                            if sel { t.text } else { t.text },
                                        );
                                        if rresp.clicked() {
                                            self.theme_kind = k;
                                            Self::apply_visuals(ctx, &self.theme());
                                            self.save_prefs();
                                            ui.close_menu();
                                        }
                                    }
                                });
                        });
                        ui.horizontal(|ui| {
                            ui.weak("UI zoom:");
                            egui::ComboBox::from_id_source("settings_zoom")
                                .selected_text(format!("{:.0}%", self.zoom * 100.0))
                                .width(80.0)
                                .show_ui(ui, |ui| {
                                    for z in [1.0_f32, 1.25, 1.5, 1.75] {
                                        if ui
                                            .selectable_label(
                                                (self.zoom - z).abs() < 0.01,
                                                format!("{:.0}%", z * 100.0),
                                            )
                                            .clicked()
                                        {
                                            self.zoom = z;
                                            ctx.set_zoom_factor(z);
                                            self.save_prefs();
                                        }
                                    }
                                });
                        });
                        ui.horizontal(|ui| {
                            ui.weak("Speed unit:");
                            egui::ComboBox::from_id_salt("settings_speed_unit")
                                .selected_text(self.speed_unit.label())
                                .width(175.0)
                                .show_ui(ui, |ui| {
                                    for u in SpeedUnit::all() {
                                        if ui
                                            .selectable_label(self.speed_unit == u, u.label())
                                            .clicked()
                                        {
                                            self.speed_unit = u;
                                            self.save_prefs();
                                        }
                                    }
                                });
                        });
                        ui.add_space(6.0);

                        // ---- startup ----
                        ui.weak(
                            egui::RichText::new("STARTUP")
                                .size(10.5)
                                .color(t.dim),
                        );
                        {
                            let ready = flags.startup_state.is_some() && !flags.startup_pending;
                            let mut v = flags.startup_state.unwrap_or(false);
                            let label = if flags.startup_pending {
                                "Run at Windows startup (applying…)"
                            } else if flags.startup_state.is_none() {
                                "Run at Windows startup (checking…)"
                            } else {
                                "Run at Windows startup"
                            };
                            let resp = ui.add_enabled(ready, egui::Checkbox::new(&mut v, label));
                            if ready && resp.clicked() {
                                let flags2 = self.flags.clone();
                                let ctx2 = ctx.clone();
                                let enable = !flags.startup_state.unwrap_or(false);
                                flags2.lock().unwrap().startup_pending = true;
                                std::thread::spawn(move || {
                                    set_startup(enable);
                                    let ok = query_startup();
                                    let mut f = flags2.lock().unwrap();
                                    f.startup_state = Some(ok);
                                    f.startup_pending = false;
                                    f.startup_loading = false;
                                    ctx2.request_repaint();
                                });
                            }
                        }
                        let start_min_allowed =
                            flags.startup_state == Some(true) && !flags.startup_pending;
                        let resp = ui.add_enabled(
                            start_min_allowed,
                            egui::Checkbox::new(
                                &mut self.start_minimized,
                                "Start minimized to tray (applies at next startup)",
                            ),
                        );
                        if resp.changed() {
                            self.save_prefs();
                        }
                        let startup_hint = if flags.startup_pending {
                            "Confirm the UAC prompt if it appears"
                        } else if flags.startup_state == Some(false) {
                            "Enable \u{201c}Run at Windows startup\u{201d} first"
                        } else {
                            "The collector keeps running in the tray; click its icon to open the dashboard"
                        };
                        ui.label(
                            egui::RichText::new(startup_hint)
                                .size(10.0)
                                .color(t.dim),
                        );
                        ui.add_space(6.0);

                        // ---- privacy ----
                        ui.weak(
                            egui::RichText::new("PRIVACY")
                                .size(10.5)
                                .color(t.dim),
                        );
                        {
                            let ready = flags.geoip_state.is_some();
                            let mut v = flags.geoip_state.unwrap_or(false);
                            let label = if ready {
                                "Resolve host countries (GeoIP, uses ip-api.com)"
                            } else {
                                "Resolve host countries (checking…)"
                            };
                            if ui
                                .add_enabled(ready, egui::Checkbox::new(&mut v, label))
                                .changed()
                            {
                                let flags2 = self.flags.clone();
                                let ctx2 = ctx.clone();
                                {
                                    let mut f = flags2.lock().unwrap();
                                    f.geoip_state = None;
                                    f.geoip_loading = true;
                                }
                                std::thread::spawn(move || {
                                    let st = set_geoip_state(v);
                                    let mut f = flags2.lock().unwrap();
                                    apply_settings_snapshot(&mut f, st);
                                    f.geoip_loading = false;
                                    ctx2.request_repaint();
                                });
                            }
                        }
                        ui.horizontal(|ui| {
                            ui.set_min_width(inner_w - 4.0);
                            let mmdb_lbl = if flags.mmdb_pending {
                                "Offline MMDB: reloading…".to_string()
                            } else if flags.mmdb_loaded {
                                format!(
                                    "Offline MMDB: loaded ({})",
                                    flags.mmdb_type.as_deref().unwrap_or("MMDB")
                                )
                            } else if let Some(ref err) = flags.mmdb_err {
                                format!("Offline MMDB error: {}", err)
                            } else {
                                "Offline MMDB: not found (geoip.mmdb)".to_string()
                            };
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(mmdb_lbl)
                                        .size(11.0)
                                        .color(if flags.mmdb_loaded { t.text } else { t.dim }),
                                )
                                .truncate(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("Open folder").clicked() {
                                        open_packetly_data_folder();
                                    }
                                    if ui
                                        .add_enabled(
                                            !flags.mmdb_pending,
                                            egui::Button::new(egui::RichText::new("Reload").size(11.0)),
                                        )
                                        .clicked()
                                    {
                                        let flags2 = self.flags.clone();
                                        let ctx2 = ctx.clone();
                                        {
                                            let mut f = flags2.lock().unwrap();
                                            f.mmdb_pending = true;
                                        }
                                        std::thread::spawn(move || {
                                            let (loaded, db_type, err) = reload_geoip_mmdb();
                                            let mut f = flags2.lock().unwrap();
                                            f.mmdb_loaded = loaded;
                                            f.mmdb_type = db_type;
                                            f.mmdb_err = err;
                                            f.mmdb_pending = false;
                                            ctx2.request_repaint();
                                        });
                                    }
                                },
                            );
                        });
                        {
                            let ready = flags.notifications_state.is_some();
                            let mut nv = flags.notifications_state.unwrap_or(false);
                            let nlabel = if ready {
                                "Desktop notifications for important alerts"
                            } else {
                                "Desktop notifications (checking…)"
                            };
                            if ui
                                .add_enabled(ready, egui::Checkbox::new(&mut nv, nlabel))
                                .changed()
                            {
                                let flags2 = self.flags.clone();
                                let ctx2 = ctx.clone();
                                {
                                    let mut f = flags2.lock().unwrap();
                                    f.notifications_state = None;
                                }
                                std::thread::spawn(move || {
                                    let st = set_notifications_state(nv);
                                    let mut f = flags2.lock().unwrap();
                                    apply_settings_snapshot(&mut f, st);
                                    ctx2.request_repaint();
                                });
                            }
                        }
                        ui.add_space(6.0);

                        // ---- storage ----
                        ui.weak(
                            egui::RichText::new("STORAGE").size(10.5).color(t.dim),
                        );
                        ui.horizontal(|ui| {
                            ui.set_min_width(inner_w - 4.0);
                            let storage_lbl = match (flags.storage_db_bytes, flags.storage_wal_bytes) {
                                (Some(db_b), Some(wal_b)) => {
                                    format!("Database: {}  •  WAL: {}", fmt_b(db_b as f64), fmt_b(wal_b as f64))
                                }
                                _ => "Database: checking…".to_string(),
                            };
                            ui.weak(egui::RichText::new(storage_lbl).size(11.0).color(t.dim));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let btn_lbl = if flags.compact_pending {
                                        "Compacting…"
                                    } else {
                                        "Compact DB"
                                    };
                                    if ui
                                        .add_enabled(
                                            !flags.compact_pending,
                                            egui::Button::new(egui::RichText::new(btn_lbl).size(11.0)),
                                        )
                                        .clicked()
                                    {
                                        let flags2 = self.flags.clone();
                                        let ctx2 = ctx.clone();
                                        {
                                            let mut f = flags2.lock().unwrap();
                                            f.compact_pending = true;
                                            f.compact_note = None;
                                        }
                                        std::thread::spawn(move || {
                                            let res = compact_storage();
                                            let mut f = flags2.lock().unwrap();
                                            match res {
                                                Ok((b_db, b_wal, a_db, a_wal)) => {
                                                    f.storage_db_bytes = Some(a_db);
                                                    f.storage_wal_bytes = Some(a_wal);
                                                    let saved = (b_db + b_wal).saturating_sub(a_db + a_wal);
                                                    f.compact_note = Some(if saved > 0 {
                                                        format!("Compacted — reclaimed {}", fmt_b(saved as f64))
                                                    } else {
                                                        "Compacted (already optimal)".to_string()
                                                    });
                                                }
                                                Err(e) => {
                                                    f.compact_note = Some(format!("Compact failed: {}", e));
                                                }
                                            }
                                            f.compact_pending = false;
                                            ctx2.request_repaint();
                                        });
                                    }
                                },
                            );
                        });
                        if let Some(ref note) = flags.compact_note {
                            ui.weak(egui::RichText::new(note).size(10.5).color(t.dim));
                        }
                        ui.add_space(6.0);

                        // ---- about ----
                        ui.weak(
                            egui::RichText::new("ABOUT").size(10.5).color(t.dim),
                        );
                        let row = |ui: &mut egui::Ui, k: &str, v: String| {
                            ui.horizontal(|ui| {
                                ui.set_min_width(inner_w - 4.0);
                                ui.weak(egui::RichText::new(k).size(11.0).color(t.dim));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(v).size(11.0),
                                            )
                                            .truncate(),
                                        );
                                    },
                                );
                            });
                        };
                        row(
                            ui,
                            "Version:",
                            snap.app_version.clone(),
                        );
                        row(ui, "API:", "127.0.0.1:8912".to_string());
                        row(
                            ui,
                            "Data:",
                            format!(
                                "{}\\Packetly",
                                std::env::var("LOCALAPPDATA").unwrap_or_default()
                            ),
                        );
                    });
            });
    }
}

/// Window/taskbar icon, embedded at compile time so every build (GNU or MSVC)
/// shows the Packetly mark instead of egui's default.
fn app_icon() -> std::sync::Arc<egui::IconData> {
    const PNG: &[u8] = include_bytes!("../../assets/packetly.png");
    let img = image::load_from_memory(PNG).expect("embedded packetly.png").to_rgba8();
    std::sync::Arc::new(egui::IconData {
        width: img.width(),
        height: img.height(),
        rgba: img.into_raw(),
    })
}

#[cfg(windows)]
mod single_instance {
    use std::ffi::c_void;

    const ERROR_ALREADY_EXISTS: u32 = 183;
    const SW_RESTORE: i32 = 9;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(attrs: *const c_void, initial_owner: i32, name: *const u16) -> *mut c_void;
        fn GetLastError() -> u32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class_name: *const u16, window_name: *const u16) -> *mut c_void;
        fn ShowWindow(hwnd: *mut c_void, cmd_show: i32) -> i32;
        fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
    }

    pub struct Guard(*mut c_void);

    impl Drop for Guard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    CloseHandle(self.0);
                }
            }
        }
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn acquire() -> Option<Guard> {
        let name = to_wide("Local\\PacketlyUI_SingleInstance_v1");
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if !handle.is_null() && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            let title = to_wide("Packetly");
            let hwnd = unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) };
            if !hwnd.is_null() {
                unsafe {
                    ShowWindow(hwnd, SW_RESTORE);
                    SetForegroundWindow(hwnd);
                }
            }
            unsafe {
                CloseHandle(handle);
            }
            return None;
        }
        Some(Guard(handle))
    }
}

#[cfg(not(windows))]
mod single_instance {
    pub struct Guard;
    pub fn acquire() -> Option<Guard> {
        Some(Guard)
    }
}

fn main() -> eframe::Result {
    let Some(_guard) = single_instance::acquire() else {
        return Ok(());
    };

    let snap: Arc<Mutex<Arc<Snapshot>>> = Arc::new(Mutex::new(Arc::new(Snapshot::default())));
    let flags: Arc<Mutex<UiFlags>> = Arc::new(Mutex::new(UiFlags::default()));
    let (tx, rx) = std::sync::mpsc::channel::<UiMsg>();
    let ui_ctx: Arc<Mutex<Option<egui::Context>>> = Arc::new(Mutex::new(None));

    // Pre-warm settings flags asynchronously at launch so opening Settings
    // for the first time never spawns blocking probes or flickers.
    {
        let flags_bg = flags.clone();
        let ctx_bg = ui_ctx.clone();
        {
            let mut f = flags_bg.lock().unwrap();
            f.startup_loading = true;
            f.geoip_loading = true;
        }
        std::thread::spawn(move || {
            let ok = query_startup();
            let st = fetch_settings_state();
            {
                let mut f = flags_bg.lock().unwrap();
                f.startup_state = Some(ok);
                f.startup_loading = false;
                apply_settings_snapshot(&mut f, st);
                f.geoip_loading = false;
            }
            if let Some(c) = ctx_bg.lock().unwrap().as_ref() {
                c.request_repaint();
            }
        });
    }

    let mut theme_kind = ThemeKind::Obsidian;
    let mut speed_unit = SpeedUnit::BytesPerSec;
    let mut graph_mode = GraphMode::Speed;
    let mut zoom = 1.0_f32;
    let mut auto_scale = true;
    let mut scale_cap = 1_000_000.0_f64;
    let mut data_scale_cap = 200_000_000.0_f64;
    let mut start_minimized = false;
    if let Ok(s) = std::fs::read_to_string(prefs_file()) {
        for line in s.lines() {
            let mut kv = line.splitn(2, '=');
            let k = kv.next().unwrap_or("");
            let v = kv.next().unwrap_or("");
            match k {
                "dark" => {
                    if theme_kind == ThemeKind::Obsidian {
                        theme_kind = if v.trim() != "false" {
                            ThemeKind::Dark
                        } else {
                            ThemeKind::Light
                        };
                    }
                }
                "zoom" => zoom = v.trim().parse().unwrap_or(1.0),
                "autoscale" => auto_scale = v.trim() != "0",
                "scalecap" => scale_cap = v.trim().parse().unwrap_or(1_000_000.0),
                "datacap" => data_scale_cap = v.trim().parse().unwrap_or(200_000_000.0),
                "startmin" => start_minimized = v.trim() != "0",
                "theme" => {
                    theme_kind = ThemeKind::from_pref(v);
                }
                "speedunit" => speed_unit = SpeedUnit::from_pref(v),
                "graphmode" => graph_mode = GraphMode::from_pref(v),
                _ => {}
            }
        }
    }
    let zoom = zoom.clamp(0.75, 2.0);

    {
        let snap = snap.clone();
        let flags_worker = flags.clone();
        let ui_ctx = ui_ctx.clone();
        let mut icon_cache: HashMap<i64, Vec<u8>> = HashMap::new();
        let mut icon_retry: HashMap<i64, (u8, std::time::Instant)> = HashMap::new();
        std::thread::spawn(move || {
            let mut tab = Tab::Graph;
            let mut sel = RangeSel::Preset(Range::M5);
            let mut period = UsagePeriod::Today;
            let mut sel_data: Option<SelData> = None;
            let mut active_detail: Option<(i64, i64, i64)> = None;
            let mut detail_dirty = false;
            let mut detail_only_wake = false;
            let mut paused_dirty = false;
            let mut tick: u64 = 0;
            let mut last_fetch_dur = Duration::ZERO;
            let mut icons_pending = false;
            loop {
                let timeout = if tick == 0 {
                    Duration::from_millis(1)
                } else if icons_pending {
                    Duration::from_millis(150)
                } else {
                    sel.refresh().saturating_sub(last_fetch_dur)
                };
                detail_only_wake = false;
                match rx.recv_timeout(timeout) {
                    Ok(msg) => match msg {
                        UiMsg::Refresh(t, s, p) => {
                            if t != tab {
                                active_detail = None;
                                detail_dirty = false;
                            }
                            tab = t;
                            sel = s;
                            period = p;
                            sel_data = None;
                            icon_retry.clear();
                            tick = 0;
                        }
                        UiMsg::AppDetail(s) => {
                            active_detail = s;
                            detail_dirty = true;
                            detail_only_wake = true;
                        }
                        UiMsg::SetQuota {
                            app_id,
                            period: q_period,
                            limit_bytes,
                        } => {
                            let body = serde_json::json!({
                                "appId": app_id,
                                "period": q_period,
                                "limitBytes": limit_bytes,
                            });
                            let res = api_post_json(&format!("{}/api/quotas", API), &body);
                            {
                                let mut f = flags_worker.lock().unwrap();
                                f.quota_err = res.err().map(|e| format!("Failed to save quota: {}", e));
                            }
                            tick = 0;
                        }
                        UiMsg::DeleteQuota {
                            app_id,
                            period: q_period,
                        } => {
                            let mut url = format!("{}/api/quotas?period={}", API, q_period);
                            if let Some(id) = app_id {
                                url.push_str(&format!("&appId={}", id));
                            }
                            let res = api_delete(&url);
                            {
                                let mut f = flags_worker.lock().unwrap();
                                f.quota_err = res.err().map(|e| format!("Failed to delete quota: {}", e));
                            }
                            tick = 0;
                        }
                        UiMsg::MarkAlertsSeen => {
                            let _ = api_post_empty(&format!("{}/api/events/seen", API));
                            tick = 0;
                        }
                        UiMsg::SetAppMuted(aid, muted) => {
                            let body = serde_json::json!({ "appId": aid, "muted": muted });
                            if let Ok(d) = api_post_json(&format!("{}/api/alerts/mute", API), &body) {
                                let prev = snap.lock().unwrap().clone();
                                let mut p2 = (*prev).clone();
                                if let Some(arr) = d["mutedAppIds"].as_array() {
                                    p2.muted_apps = arr.iter().filter_map(|v| v.as_i64()).collect();
                                } else if muted {
                                    p2.muted_apps.insert(aid);
                                } else {
                                    p2.muted_apps.remove(&aid);
                                }
                                *snap.lock().unwrap() = Arc::new(p2);
                                if let Some(ctx) = ui_ctx.lock().unwrap().as_ref() {
                                    ctx.request_repaint();
                                }
                            }
                            tick = 0;
                        }
                        UiMsg::ScrubRange(sr) => {
                            let prev = snap.lock().unwrap().clone();
                            let mut p2 = (*prev).clone();
                            p2.scrub_lanwan = sr.and_then(|(t0, t1)| {
                                fetch_json(&format!(
                                    "{}/api/traffic?range=custom&from={}&to={}&group=lan",
                                    API, t0 as i64, t1 as i64
                                ))
                                .ok()
                                .map(|d| LanWan {
                                    lan_in: d["lanIn"].as_f64().unwrap_or(0.0),
                                    lan_out: d["lanOut"].as_f64().unwrap_or(0.0),
                                    wan_in: d["wanIn"].as_f64().unwrap_or(0.0),
                                    wan_out: d["wanOut"].as_f64().unwrap_or(0.0),
                                    live_in_bps: 0.0,
                                    live_out_bps: 0.0,
                                })
                            });
                            *snap.lock().unwrap() = Arc::new(p2);
                            if let Some(ctx) = ui_ctx.lock().unwrap().as_ref() {
                                ctx.request_repaint();
                            }
                        }
                        UiMsg::Selection(s) => match s {
                            None => {
                                sel_data = None;
                            }
                            Some((t0, t1)) => {
                                let hosts = fetch_json(&format!(
                                    "{}/api/hosts?range=custom&from={}&to={}&limit=4",
                                    API, t0 as i64, t1 as i64
                                ))
                                .ok()
                                .and_then(|d| {
                                    d["hosts"].as_array().map(|arr| {
                                        arr.iter()
                                            .map(|h| HostRow {
                                                label: h["hostname"]
                                                    .as_str()
                                                    .map(|x| x.to_string())
                                                    .unwrap_or_else(|| {
                                                        h["ip"].as_str().unwrap_or("?").to_string()
                                                    }),
                                                region: h["region"]
                                                    .as_str()
                                                    .map(|x| x.to_string()),
                                                in_bytes: h["inBytes"].as_f64().unwrap_or(0.0),
                                                out_bytes: h["outBytes"].as_f64().unwrap_or(0.0),
                                            })
                                            .collect()
                                    })
                                })
                                .unwrap_or_default();
                                let lanwan = fetch_json(&format!(
                                    "{}/api/traffic?range=custom&from={}&to={}&group=lan",
                                    API, t0 as i64, t1 as i64
                                ))
                                .ok()
                                .map(|d| LanWan {
                                    lan_in: d["lanIn"].as_f64().unwrap_or(0.0),
                                    lan_out: d["lanOut"].as_f64().unwrap_or(0.0),
                                    wan_in: d["wanIn"].as_f64().unwrap_or(0.0),
                                    wan_out: d["wanOut"].as_f64().unwrap_or(0.0),
                                    live_in_bps: 0.0,
                                    live_out_bps: 0.0,
                                })
                                .unwrap_or_default();
                                // apps with host counts + exact totals for the selected period
                                let applist_json = fetch_json(&format!(
                                    "{}/api/applist?from={}&to={}&limit=50",
                                    API, t0 as i64, t1 as i64
                                ))
                                .ok();
                                let apps: Vec<SelApp> = applist_json
                                    .as_ref()
                                    .and_then(|d| {
                                        d["apps"].as_array().map(|arr| {
                                            arr.iter()
                                                .map(|a| SelApp {
                                                    app_id: a["appId"].as_i64().unwrap_or(0),
                                                    name: clean_app_display(
                                                        a["name"].as_str().unwrap_or("?"),
                                                    ),
                                                    host_count: a["hostCount"].as_i64().unwrap_or(0),
                                                    in_bytes: a["inBytes"].as_f64().unwrap_or(0.0),
                                                    out_bytes: a["outBytes"].as_f64().unwrap_or(0.0),
                                                })
                                                .collect()
                                        })
                                    })
                                    .unwrap_or_default();
                                let fallback_in: f64 = apps.iter().map(|a| a.in_bytes).sum();
                                let fallback_out: f64 = apps.iter().map(|a| a.out_bytes).sum();
                                let total_in = applist_json
                                    .as_ref()
                                    .and_then(|d| d["totalIn"].as_f64())
                                    .unwrap_or(fallback_in);
                                let total_out = applist_json
                                    .as_ref()
                                    .and_then(|d| d["totalOut"].as_f64())
                                    .unwrap_or(fallback_out);
                                sel_data = Some(SelData {
                                    t0,
                                    t1,
                                    total_in,
                                    total_out,
                                    lanwan,
                                    hosts,
                                    apps,
                                });
                                paused_dirty = true;
                            }
                        },
                    },
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
                // selection active -> pause live refreshes (the whole view
                // freezes so the selected range stays in focus; a plain click
                // on the plot clears the selection and unpauses)
                if sel_data.is_some() {
                    // paused: republish the frozen snapshot when selection or
                    // app detail state changed (including closing the popup)
                    if paused_dirty || detail_dirty {
                        let prev = snap.lock().unwrap().clone();
                        let mut p2 = (*prev).clone();
                        p2.sel = sel_data.clone();
                        if detail_dirty {
                            p2.app_detail = if let Some((aid, f, t)) = active_detail {
                                fetch_json(&format!(
                                    "{}/api/appinfo?app_id={}&from={}&to={}",
                                    API, aid, f, t
                                ))
                                .ok()
                                .map(|d| parse_appinfo(&d, aid, f, t))
                                .or_else(|| p2.app_detail.clone())
                            } else {
                                None
                            };
                            detail_dirty = false;
                        }
                        // Fetch any missing icons for selection-popup / detail apps even while paused
                        // so drag-selected apps never sit on generic placeholders.
                        let mut p_want: Vec<i64> = Vec::new();
                        if let Some((aid, _, _)) = active_detail {
                            if aid > 0 && !icon_cache.contains_key(&aid) {
                                p_want.push(aid);
                            }
                        }
                        if let Some(ref s) = p2.sel {
                            for a in &s.apps {
                                if a.app_id > 0
                                    && !icon_cache.contains_key(&a.app_id)
                                    && !p_want.contains(&a.app_id)
                                {
                                    p_want.push(a.app_id);
                                }
                            }
                        }
                        let mut icon_added = false;
                        for aid in p_want.into_iter().take(24) {
                            if let Ok(resp) = api_get(
                                &format!("{}/api/icon?app_id={}", API, aid),
                                Duration::from_secs(2),
                            ) {
                                if resp.status() == 200 {
                                    let mut bytes = Vec::new();
                                    use std::io::Read;
                                    if resp
                                        .into_reader()
                                        .take(200_000)
                                        .read_to_end(&mut bytes)
                                        .is_ok()
                                        && !bytes.is_empty()
                                    {
                                        icon_cache.insert(aid, bytes);
                                        icon_retry.remove(&aid);
                                        icon_added = true;
                                    }
                                }
                            }
                        }
                        if icon_added {
                            p2.icons = icon_cache.clone();
                        }
                        *snap.lock().unwrap() = Arc::new(p2);
                        paused_dirty = false;
                        if let Some(ctx) = ui_ctx.lock().unwrap().as_ref() {
                            ctx.request_repaint();
                        }
                    }
                    continue;
                }

                // Fast-path for opening or closing the App Detail popup so it responds
                // instantly without waiting for a full traffic/hosts snapshot fetch.
                if detail_only_wake && tick > 0 {
                    let prev = snap.lock().unwrap().clone();
                    let mut p2 = (*prev).clone();
                    p2.app_detail = if let Some((aid, f, t)) = active_detail {
                        let fetched = fetch_json(&format!(
                            "{}/api/appinfo?app_id={}&from={}&to={}",
                            API, aid, f, t
                        ))
                        .ok()
                        .map(|d| parse_appinfo(&d, aid, f, t));
                        if aid > 0 && !icon_cache.contains_key(&aid) {
                            if let Ok(resp) = api_get(
                                &format!("{}/api/icon?app_id={}", API, aid),
                                Duration::from_secs(2),
                            ) {
                                if resp.status() == 200 {
                                    let mut bytes = Vec::new();
                                    use std::io::Read;
                                    if resp
                                        .into_reader()
                                        .take(200_000)
                                        .read_to_end(&mut bytes)
                                        .is_ok()
                                        && !bytes.is_empty()
                                    {
                                        icon_cache.insert(aid, bytes);
                                        icon_retry.remove(&aid);
                                        p2.icons = icon_cache.clone();
                                    }
                                }
                            }
                        }
                        fetched.or_else(|| p2.app_detail.clone())
                    } else {
                        None
                    };
                    detail_dirty = false;
                    *snap.lock().unwrap() = Arc::new(p2);
                    if let Some(ctx) = ui_ctx.lock().unwrap().as_ref() {
                        ctx.request_repaint();
                    }
                    continue;
                }

                let fetch_t0 = std::time::Instant::now();
                let prev_snap = snap.lock().unwrap().clone();
                let mut fresh = Some(fetch_snapshot(
                    &tab,
                    &sel,
                    period,
                    if prev_snap.traffic.is_some() {
                        Some(prev_snap.as_ref())
                    } else {
                        None
                    },
                    tick,
                ));
                last_fetch_dur = fetch_t0.elapsed();
                tick = tick.wrapping_add(1);
                if let Some(fr) = fresh.as_mut() {
                    if let Some((aid, f, t)) = active_detail {
                        if detail_dirty || tick % 5 == 0 || prev_snap.app_detail.is_none() {
                            let detail = fetch_json(&format!(
                                "{}/api/appinfo?app_id={}&from={}&to={}",
                                API, aid, f, t
                            ))
                            .ok()
                            .map(|d| parse_appinfo(&d, aid, f, t));
                            fr.app_detail = detail.or_else(|| prev_snap.app_detail.clone());
                        } else {
                            fr.app_detail = prev_snap.app_detail.clone();
                        }
                    } else {
                        fr.app_detail = None;
                    }
                    detail_dirty = false;
                }
                icons_pending = false;
                if let Some(fr) = fresh.as_mut() {
                    fr.sel = sel_data.clone();
                    // Preserve display priority (top-usage apps first) while deduplicating.
                    let mut seen: HashSet<i64> = HashSet::new();
                    let mut want: Vec<i64> = Vec::new();
                    let mut push_id = |id: i64| {
                        if id > 0 && seen.insert(id) {
                            want.push(id);
                        }
                    };
                    for a in &fr.apps {
                        push_id(a.id);
                    }
                    for r in &fr.usage_per_app {
                        push_id(r.id);
                    }
                    for q in &fr.quotas {
                        if let Some(id) = q.app_id {
                            push_id(id);
                        }
                    }
                    for e in &fr.events {
                        if let Some(id) = e.app_id {
                            push_id(id);
                        }
                    }
                    if let Some(ref d) = fr.app_detail {
                        push_id(d.app_id);
                    }
                    if let Some(ref s) = fr.sel {
                        for a in &s.apps {
                            push_id(a.app_id);
                        }
                    }
                    for (id, _) in fr.all_apps.iter().take(60) {
                        push_id(*id);
                    }
                    let now_inst = std::time::Instant::now();
                    let mut fetched = 0;
                    for id in want {
                        if icon_cache.contains_key(&id) {
                            continue;
                        }
                        if let Some(&(attempts, next_at)) = icon_retry.get(&id) {
                            if attempts >= 3 || now_inst < next_at {
                                continue;
                            }
                        }
                        if fetched >= 40 {
                            icons_pending = true;
                            break;
                        }
                        fetched += 1;
                        match api_get(
                            &format!("{}/api/icon?app_id={}", API, id),
                            Duration::from_secs(3),
                        ) {
                            Ok(resp) => {
                                if resp.status() == 200 {
                                    let mut bytes = Vec::new();
                                    use std::io::Read;
                                    if resp
                                        .into_reader()
                                        .take(200_000)
                                        .read_to_end(&mut bytes)
                                        .is_ok()
                                        && !bytes.is_empty()
                                    {
                                        icon_cache.insert(id, bytes);
                                        icon_retry.remove(&id);
                                    } else {
                                        let prev_n = icon_retry.get(&id).map(|x| x.0).unwrap_or(0);
                                        let backoff = match prev_n {
                                            0 => 3,
                                            1 => 15,
                                            _ => 60,
                                        };
                                        icon_retry.insert(
                                            id,
                                            (prev_n + 1, now_inst + Duration::from_secs(backoff)),
                                        );
                                    }
                                } else {
                                    let prev_n = icon_retry.get(&id).map(|x| x.0).unwrap_or(0);
                                    let backoff = match prev_n {
                                        0 => 3,
                                        1 => 15,
                                        _ => 60,
                                    };
                                    icon_retry.insert(
                                        id,
                                        (prev_n + 1, now_inst + Duration::from_secs(backoff)),
                                    );
                                }
                            }
                            Err(_) => {
                                let prev_n = icon_retry.get(&id).map(|x| x.0).unwrap_or(0);
                                let backoff = match prev_n {
                                    0 => 3,
                                    1 => 15,
                                    _ => 60,
                                };
                                icon_retry.insert(
                                    id,
                                    (prev_n + 1, now_inst + Duration::from_secs(backoff)),
                                );
                            }
                        }
                    }
                    for row in fr.apps.iter_mut() {
                        row.icon = icon_cache.get(&row.id).cloned();
                    }
                    fr.icons = icon_cache.clone();
                }
                if let Some(fr) = fresh {
                    *snap.lock().unwrap() = Arc::new(fr);
                }
                if let Some(ctx) = ui_ctx.lock().unwrap().as_ref() {
                    ctx.request_repaint();
                }
            }
        });
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1240.0, 820.0])
            .with_min_inner_size([940.0, 640.0])
            .with_title("Packetly")
            .with_icon(app_icon()),
        ..Default::default()
    };

    let snap_for_app = snap.clone();
    let flags_for_app = flags.clone();
    let ctx_holder = ui_ctx.clone();
    let zoom0 = zoom;
    eframe::run_native(
        "Packetly",
        options,
        Box::new(move |cc| {
            install_fonts(&cc.egui_ctx);
            cc.egui_ctx.set_zoom_factor(zoom0);
            *ctx_holder.lock().unwrap() = Some(cc.egui_ctx.clone());
            Ok(Box::new(PacketlyApp {
                tab: Tab::Graph,
                sel: RangeSel::Preset(Range::M5),
                cal_view: (2026, 1),
                cal_anchor: None,
                show_custom: false,
                period: UsagePeriod::Today,
                zoom: zoom0,
                theme_kind,
                speed_unit,
                graph_mode,
                snap: snap_for_app,
                tx,
                cache: Mutex::new(ChartCache {
                    version: 0,
                    theme: theme_kind,
                    pivot: None,
                    rendered: None,
                    mini: None,
                }),
                icon_tex: HashMap::new(),
                icon_tex_hash: HashMap::new(),
                quota_app: String::new(),
                quota_period: "daily".to_string(),
                quota_value: String::new(),
                quota_unit: 1_000_000,
                quota_err: None,
                auto_scale,
                scale_cap,
                data_scale_cap,
                show_scale: false,
                sel_drag: None,
                sel_drag_start_px: None,
                traffic_sort: SortKey::Total,
                traffic_filter: String::new(),
                usage_sort: SortKey::Total,
                usage_filter: String::new(),
                alert_filter: AlertFilter::Important,
                alert_range: AlertRange::AllTime,
                alert_search: String::new(),
                alert_filter_open: false,
                alert_range_open: false,
                alert_expanded: None,
                sel_sort: SortKey::Total,
                detail_tab: 0,
                detail_sort: SortKey::Down,
                settings_open: false,
                start_minimized,
                flags: flags_for_app,
                anim_x1: 0.0,
                base_x0: 0.0,
                base_x1: 0.0,
                anim_y_top: 0.0,
                anim_k: 1.0,
                anim_last: None,
                anim_sel_key: String::new(),
                clock_unix0: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs_f64())
                    .unwrap_or(0.0),
                clock_inst0: std::time::Instant::now(),
                scrub_lo: 0.0,
                scrub_hi: 1.0,
                scrub_drag: ScrubDrag::None,
                export_note: None,
            }))
        }),
    )
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (key, file) in [
        ("segoe_ui", "C:/Windows/Fonts/segoeui.ttf"),
        ("segoe_ui_bold", "C:/Windows/Fonts/segoeuib.ttf"),
        ("segoe_sym", "C:/Windows/Fonts/seguisym.ttf"),
    ] {
        match std::fs::read(file) {
            Ok(bytes) => {
                fonts.font_data.insert(key.to_string(), egui::FontData::from_owned(bytes));
            }
            Err(_) => continue,
        }
    }
    if fonts.font_data.contains_key("segoe_ui") {
        let fam = fonts.families.entry(egui::FontFamily::Proportional).or_default();
        fam.insert(0, "segoe_ui".into());
    }
    if fonts.font_data.contains_key("segoe_sym") {
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .push("segoe_sym".into());
        fonts
            .families
            .entry(egui::FontFamily::Monospace)
            .or_default()
            .push("segoe_sym".into());
    }
    // Named bold font family for high-contrast alert spans; falls back gracefully
    // to Proportional if segoeuib.ttf is not present.
    let mut bold_chain = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    if fonts.font_data.contains_key("segoe_ui_bold") {
        bold_chain.insert(0, "segoe_ui_bold".into());
    }
    fonts
        .families
        .insert(egui::FontFamily::Name("bold".into()), bold_chain);
    ctx.set_fonts(fonts);
}

impl PacketlyApp {
    /// App details: click any app row (Traffic, Usage, selection popup) to open
    /// bandwidth / name / path / version / publisher plus the app's hosts and
    /// alerts for the selected period.
    fn app_detail_popup(&mut self, ctx: &egui::Context) {
        let (detail, muted_set) = {
            let snap = self.snap.lock().unwrap().clone();
            (snap.app_detail.clone(), snap.muted_apps.clone())
        };
        let Some(d) = detail else { return };
        let t = self.theme();
        let dark = t.text.r() > 128;
        egui::Area::new(egui::Id::new("app-detail"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::LEFT_BOTTOM, [14.0, -14.0])
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .fill(t.card)
                    .rounding(8.0)
                    .stroke(egui::Stroke::new(1.0_f32, t.border))
                    .show(ui, |ui| {
                        ui.set_min_width(470.0);
                        ui.set_max_width(470.0);

                        // header
                        ui.horizontal(|ui| {
                            let (icon_rect, _) = ui.allocate_exact_size(
                                egui::vec2(24.0, 24.0),
                                egui::Sense::hover(),
                            );
                            let icon = self.resolve_app_icon(ctx, d.app_id, &d.name);
                            paint_resolved_app_icon(ui.painter(), icon_rect, &icon, dark);
                            ui.strong(egui::RichText::new(&d.name).size(14.0).color(t.text));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("✕").clicked() {
                                        let _ = self.tx.send(UiMsg::AppDetail(None));
                                    }
                                    if d.app_id > 0 {
                                        let is_muted = muted_set.contains(&d.app_id);
                                        let m_lbl = if is_muted { "Unmute alerts" } else { "Mute alerts" };
                                        if ui.small_button(m_lbl).clicked() {
                                            let _ = self.tx.send(UiMsg::SetAppMuted(d.app_id, !is_muted));
                                        }
                                    }
                                },
                            );
                        });

                        // tabs
                        ui.horizontal(|ui| {
                            let tabs: [(String, usize); 3] = [
                                ("Info".to_string(), 0),
                                (format!("Hosts ({})", d.hosts.len()), 1),
                                (format!("Alerts ({})", d.alert_count), 2),
                            ];
                            for (label, idx) in &tabs {
                                if ui
                                    .selectable_label(self.detail_tab == *idx, label.as_str())
                                    .clicked()
                                {
                                    self.detail_tab = *idx;
                                }
                            }
                        });
                        ui.separator();

                        match self.detail_tab {
                            0 => {
                                // Info
                                let row = |ui: &mut egui::Ui, k: &str, v: egui::RichText| {
                                    ui.horizontal(|ui| {
                                        ui.set_min_width(430.0);
                                        ui.weak(
                                            egui::RichText::new(k).size(11.5).color(t.dim),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.add(
                                                    egui::Label::new(v.size(11.5))
                                                        .truncate(),
                                                );
                                            },
                                        );
                                    });
                                };
                                ui.add_space(2.0);
                                row(
                                    ui,
                                    "Bandwidth:",
                                    egui::RichText::new(format!(
                                        "↓ {}   ↑ {}",
                                        fmt_b(d.in_bytes),
                                        fmt_b(d.out_bytes)
                                    ))
                                    .color(t.text),
                                );
                                row(
                                    ui,
                                    "Name:",
                                    egui::RichText::new(&d.name).color(t.text),
                                );
                                row(
                                    ui,
                                    "Path:",
                                    egui::RichText::new(
                                        d.path.as_deref().unwrap_or("—"),
                                    )
                                    .color(t.text),
                                );
                                row(
                                    ui,
                                    "Version:",
                                    egui::RichText::new(
                                        d.version.as_deref().unwrap_or("—"),
                                    )
                                    .color(t.text),
                                );
                                row(
                                    ui,
                                    "Publisher:",
                                    egui::RichText::new(
                                        d.publisher.as_deref().unwrap_or("—"),
                                    )
                                    .color(t.text),
                                );
                                ui.add_space(4.0);
                            }
                            1 => {
                                // Hosts
                                let mut hosts = d.hosts.clone();
                                let tie = |a: &AppHostRow, b: &AppHostRow| {
                                    a.label
                                        .to_lowercase()
                                        .cmp(&b.label.to_lowercase())
                                        .then_with(|| a.label.cmp(&b.label))
                                };
                                match self.detail_sort {
                                    SortKey::Name => hosts.sort_by(tie),
                                    SortKey::Up => hosts.sort_by(|a, b| {
                                        b.out_bytes
                                            .partial_cmp(&a.out_bytes)
                                            .unwrap_or(std::cmp::Ordering::Equal)
                                            .then_with(|| tie(a, b))
                                    }),
                                    SortKey::Down => hosts.sort_by(|a, b| {
                                        b.in_bytes
                                            .partial_cmp(&a.in_bytes)
                                            .unwrap_or(std::cmp::Ordering::Equal)
                                            .then_with(|| tie(a, b))
                                    }),
                                    _ => hosts.sort_by(|a, b| {
                                        (b.in_bytes + b.out_bytes)
                                            .partial_cmp(&(a.in_bytes + a.out_bytes))
                                            .unwrap_or(std::cmp::Ordering::Equal)
                                            .then_with(|| tie(a, b))
                                    }),
                                }
                                ui.horizontal(|ui| {
                                    ui.weak(
                                        egui::RichText::new("Sort")
                                            .size(10.5)
                                            .color(t.dim),
                                    );
                                    egui::ComboBox::from_id_source("detail_host_sort")
                                        .selected_text(self.detail_sort.label())
                                        .width(86.0)
                                        .show_ui(ui, |ui| {
                                            for k in SortKey::host_keys() {
                                                ui.selectable_value(
                                                    &mut self.detail_sort,
                                                    k,
                                                    k.label(),
                                                );
                                            }
                                        });
                                });
                                egui::ScrollArea::vertical()
                                    .max_height(210.0)
                                    .show(ui, |ui| {
                                        if hosts.is_empty() {
                                            ui.weak("no hosts in this period");
                                        }
                                        for h in &hosts {
                                            ui.horizontal(|ui| {
                                                ui.set_min_width(430.0);
                                                if let Some(rg) = h.region.as_deref() {
                                                    flag_ui(ui, rg);
                                                }
                                                ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(&h.label)
                                                            .size(11.5)
                                                            .color(t.text),
                                                    )
                                                    .truncate(),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.weak(
                                                            egui::RichText::new(format!(
                                                                "↑ {}",
                                                                fmt_b(h.out_bytes)
                                                            ))
                                                            .color(t.out_c),
                                                        );
                                                        ui.weak(
                                                            egui::RichText::new(format!(
                                                                "↓ {}",
                                                                fmt_b(h.in_bytes)
                                                            ))
                                                            .color(t.in_c),
                                                        );
                                                    },
                                                );
                                            });
                                        }
                                    });
                                ui.add_space(2.0);
                            }
                            _ => {
                                // Alerts for this app (prefer direct /api/appinfo alerts; fall back to snapshot events)
                                let snap = self.snap.lock().unwrap().clone();
                                let mine: Vec<&EventRow> = if !d.alerts.is_empty() {
                                    d.alerts.iter().collect()
                                } else {
                                    snap.events
                                        .iter()
                                        .filter(|e| {
                                            e.app_id == Some(d.app_id)
                                                || e.app_name.as_deref() == Some(d.name.as_str())
                                        })
                                        .collect()
                                };
                                egui::ScrollArea::vertical()
                                    .max_height(210.0)
                                    .show(ui, |ui| {
                                        if mine.is_empty() {
                                            ui.weak("no alerts for this app");
                                        }
                                        for e in mine {
                                            let parsed = parse_alert(e);
                                            ui.vertical(|ui| {
                                                ui.spacing_mut().item_spacing.y = 1.0;
                                                ui.horizontal(|ui| {
                                                    ui.set_min_width(430.0);
                                                    ui.add(
                                                        egui::Label::new(
                                                            egui::RichText::new(&parsed.plain)
                                                                .size(11.5)
                                                                .color(t.text),
                                                        )
                                                        .truncate(),
                                                    );
                                                });
                                                ui.horizontal(|ui| {
                                                    ui.weak(
                                                        egui::RichText::new(format!(
                                                            "{} · {}",
                                                            alert_category(e.kind),
                                                            alert_full_time_str(e.ts)
                                                        ))
                                                        .size(10.5)
                                                        .color(t.dim),
                                                    );
                                                });
                                            });
                                            ui.add_space(4.0);
                                        }
                                    });
                                ui.add_space(2.0);
                            }
                        }
                    });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_host_rejects_fc_fd_domains_and_accepts_private_ips() {
        assert!(!is_local_host("fcm.googleapis.com"));
        assert!(!is_local_host("fd.example.com"));
        assert!(!is_local_host("1.1.1.1"));
        assert!(is_local_host("192.168.1.10"));
        assert!(is_local_host("10.0.0.1"));
        assert!(is_local_host("172.16.5.2"));
        assert!(!is_local_host("172.32.0.1"));
        assert!(is_local_host("fd00::1"));
        assert!(is_local_host("fe80::1"));
        assert!(is_local_host("::1"));
        assert!(is_local_host("printer.local"));
    }

    #[test]
    fn rebin_and_bucket_unit_behave_cleanly() {
        assert_eq!(rebin_factor(300, 1.0), 1);
        assert_eq!(rebin_factor(1440, 60.0), 5);
        assert_eq!(bucket_unit(1.0), "/s");
        assert_eq!(bucket_unit(60.0), "/m");
        assert_eq!(bucket_unit(300.0), "/5m");
        assert_eq!(bucket_unit(1800.0), "/30m");
        assert_eq!(bucket_unit(3600.0), "/h");
        assert_eq!(bucket_unit(86400.0), "/d");
    }

    #[test]
    fn fmt_b_uses_decimal_units() {
        assert_eq!(fmt_b(512.0), "512 B");
        assert_eq!(fmt_b(1_500.0), "1.50 KB");
        assert_eq!(fmt_b(1_000_000.0), "1.00 MB");
        assert_eq!(fmt_b(1_000_000_000.0), "1.00 GB");
    }

    #[test]
    fn sort_traffic_rows_is_deterministic_on_ties() {
        let mut rows = vec![
            TrafficRow {
                label: "Zed".into(),
                sub: None,
                icon: RowIcon::App(2),
                in_bytes: 500.0,
                out_bytes: 500.0,
            },
            TrafficRow {
                label: "Alpha".into(),
                sub: None,
                icon: RowIcon::App(1),
                in_bytes: 200.0,
                out_bytes: 800.0,
            },
        ];
        sort_traffic_rows(&mut rows, SortKey::Total);
        assert_eq!(rows[0].label, "Alpha");
        sort_traffic_rows(&mut rows, SortKey::Down);
        assert_eq!(rows[0].label, "Zed");
        sort_traffic_rows(&mut rows, SortKey::Up);
        assert_eq!(rows[0].label, "Alpha");
    }

    #[test]
    fn local_day_bounds_cover_single_calendar_day() {
        let (s, e) = local_day_bounds(2026, 6, 15);
        assert!(e >= s + 86399 - 3600);
        assert_eq!(local_date_of(s), local_date_of(e));
        assert_ne!(local_date_of(s), local_date_of(e + 1));
    }

    #[test]
    fn flags_support_uk_and_baltics() {
        for code in ["GB", "UK", "NO", "EE", "LT", "LV", "LU"] {
            assert!(flag_known(code), "missing flag for {}", code);
        }
    }

    #[test]
    fn scrub_drag_clamps_span_and_pans_cleanly() {
        let (lo, hi) = apply_scrub_drag(0.0, 1.0, ScrubDrag::Left, 0.999);
        assert!(lo <= 0.9801 && hi == 1.0, "left handle preserves min span");
        let (lo2, hi2) = apply_scrub_drag(0.2, 0.4, ScrubDrag::Pan { anchor_frac: 0.3, orig_lo: 0.2, orig_hi: 0.4 }, 0.95);
        assert!((hi2 - lo2 - 0.2).abs() < 1e-6 && hi2 == 1.0, "pan clamps at right edge keeping span");
    }

    #[test]
    fn csv_and_json_export_escape_and_format() {
        assert_eq!(csv_escape("plain"), "plain");
        assert_eq!(csv_escape("a,\"b\""), "\"a,\"\"b\"\"\"");
        let csv = export_traffic_csv(
            "3h",
            &[AppRow {
                id: 1,
                name: "Demo, Inc".into(),
                icon: None,
                in_bytes: 1200.0,
                out_bytes: 300.0,
            }],
            &[],
        );
        assert!(csv.contains("\"Demo, Inc\",,1200,300,1500"));
        let json = export_usage_json(
            "Today",
            &[UsageAppRow {
                id: 7,
                name: "Browser".into(),
                in_bytes: 400.0,
                out_bytes: 100.0,
                total_bytes: 500.0,
            }],
            500.0,
        );
        assert!(json.contains("\"totalBytes\": 500"));
        assert!(json.contains("\"name\": \"Browser\""));
    }

    #[test]
    fn arc_label_layout_fits_inside_semicircle_without_collision() {
        let arc_r = 35.0_f32;
        let stroke_w = 4.2_f32;
        let max_inner = 2.0_f32 * (arc_r - stroke_w * 0.5) - 8.0_f32; // 57.8 px

        for sample in ["0 B", "12.29 MB", "999.99 GB"] {
            let l = compute_arc_label_layout(arc_r, stroke_w, sample);
            assert!(
                l.max_text_w <= max_inner + 0.01,
                "{}: max_text_w {} > inner {}",
                sample,
                l.max_text_w,
                max_inner
            );
            let est_width = (sample.chars().count() as f32) * l.font_size * 0.56;
            assert!(
                est_width <= l.max_text_w,
                "{}: est_width {} > max_text_w {}",
                sample,
                est_width,
                l.max_text_w
            );
            assert!(
                l.total_offset_y - l.bell_offset_y >= 14.0_f32,
                "{}: bell too close to total ({} vs {})",
                sample,
                l.bell_offset_y,
                l.total_offset_y
            );
            assert!(
                l.bell_offset_y.abs() < arc_r - stroke_w,
                "{}: bell exceeds arch top",
                sample
            );
        }

        let wide = compute_arc_label_layout(arc_r, stroke_w, "999.99 GB");
        assert!(
            wide.font_size <= 11.0_f32,
            "999.99 GB font_size should shrink to <= 11.0, got {}",
            wide.font_size
        );
    }

    #[test]
    fn live_viewport_scrolls_minimap_smoothly_right_to_left() {
        let vp0 = compute_live_viewport(1000.0, 1300.0, 1.0, true, 1300.0);
        let vp25 = compute_live_viewport(1000.0, 1300.0, 1.0, true, 1300.25);
        let vp50 = compute_live_viewport(1000.0, 1300.0, 1.0, true, 1300.5);

        assert!((vp0.x1 - 1293.0).abs() < 1e-6);
        assert!((vp0.x0 - 1008.0).abs() < 1e-6);
        assert!((vp0.vis_span - 285.0).abs() < 1e-6);
        assert!((vp25.x1 - 1293.25).abs() < 1e-6 && (vp25.x0 - 1008.25).abs() < 1e-6);
        assert!((vp50.x1 - 1293.5).abs() < 1e-6 && (vp50.x0 - 1008.5).abs() < 1e-6);

        let x_at_0 = project_mini_x(1150.0, vp0.x0, vp0.x1, 0.0, 600.0);
        let x_at_25 = project_mini_x(1150.0, vp25.x0, vp25.x1, 0.0, 600.0);
        let x_at_50 = project_mini_x(1150.0, vp50.x0, vp50.x1, 0.0, 600.0);
        assert!(
            x_at_0 > x_at_25 && x_at_25 > x_at_50,
            "fixed ts must move right-to-left smoothly: {}, {}, {}",
            x_at_0,
            x_at_25,
            x_at_50
        );
    }

    #[test]
    fn sel_popup_pos_clears_y_axis_and_flips_near_right_edge() {
        let frame = egui::Rect::from_min_max(
            egui::Pos2::new(20.0, 50.0),
            egui::Pos2::new(1020.0, 550.0),
        );
        let popup_w = 392.0_f32;
        let popup_h = 300.0_f32;
        let y_gutter = 80.0_f32;
        let min_x = 100.0_f32; // frame.left() + y_gutter
        let max_x = 620.0_f32; // frame.right() - popup_w - 8.0

        // 1. Selection on the left half -> sits cleanly to the right of selection
        let p_left = compute_sel_popup_pos(frame, 120.0, 220.0, popup_w, popup_h, y_gutter);
        assert!((p_left.x - 232.0).abs() < 0.01, "expected 232.0, got {}", p_left.x);
        assert!(p_left.y >= 58.0 && p_left.y <= 242.0, "y out of frame: {}", p_left.y);

        // 2. Selection near the right edge -> flips to the left of selection
        let p_right = compute_sel_popup_pos(frame, 700.0, 860.0, popup_w, popup_h, y_gutter);
        assert!((p_right.x - 296.0).abs() < 0.01, "expected 296.0, got {}", p_right.x);

        // 3. Selection inside Y-axis gutter -> pushed past Y-axis labels
        let p_gutter = compute_sel_popup_pos(frame, 25.0, 60.0, popup_w, popup_h, y_gutter);
        assert!(p_gutter.x >= min_x - 0.01, "covered Y-axis gutter: {}", p_gutter.x);

        // 4. Wide selection spanning most of plot -> clamped inside [min_x, max_x]
        let p_wide = compute_sel_popup_pos(frame, 50.0, 950.0, popup_w, popup_h, y_gutter);
        assert!(
            p_wide.x >= min_x - 0.01 && p_wide.x <= max_x + 0.01,
            "wide selection escaped bounds [{}, {}]: {}",
            min_x,
            max_x,
            p_wide.x
        );

        // 5. Reversed selection coordinates behave identically
        let p_rev = compute_sel_popup_pos(frame, 860.0, 700.0, popup_w, popup_h, y_gutter);
        assert!((p_rev.x - p_right.x).abs() < 0.01);
    }

    #[test]
    fn selection_header_omits_duplicate_date_and_formats_duration() {
        let (day_start, _) = local_day_bounds(2026, 6, 15);
        let t0 = (day_start + 19 * 3600 + 60 + 31) as f64; // 2026-06-15 19:01:31

        // 1. Same-day 79s span: no duplicated date, compact duration
        let (range, dur) = fmt_selection_header(t0, t0 + 79.0);
        assert_eq!(range, "19:01:31 – 19:02:50");
        assert_eq!(dur, "1m 19s");

        // 2. Sub-minute span
        let (range_s, dur_s) = fmt_selection_header(t0, t0 + 45.0);
        assert_eq!(range_s, "19:01:31 – 19:02:16");
        assert_eq!(dur_s, "45s");

        // 3. Multi-hour same-day span
        let h0 = (day_start + 3600) as f64;
        let (range_h, dur_h) = fmt_selection_header(h0, h0 + 2.0 * 3600.0 + 15.0 * 60.0);
        assert_eq!(range_h, "01:00:00 – 03:15:00");
        assert_eq!(dur_h, "2h 15m");

        // 4. Cross-day span includes both dates and days+hours duration
        let d0 = (day_start + 10 * 3600) as f64;
        let (range_d, dur_d) = fmt_selection_header(d0, d0 + 26.0 * 3600.0);
        assert_eq!(range_d, "06-15 10:00 – 06-16 12:00");
        assert_eq!(dur_d, "1d 2h");

        // 5. Reversed inputs normalize cleanly
        assert_eq!(fmt_selection_header(t0 + 79.0, t0), (range, dur));
    }

    #[test]
    fn classify_sel_host_assigns_consistent_icons_and_cleans_localmachine() {
        assert_eq!(
            classify_sel_host("www.tokenrouter.com", Some("US")),
            (RowIcon::Flag("US".into()), "www.tokenrouter.com".into())
        );
        assert_eq!(
            classify_sel_host("www.example.de", Some("de")),
            (RowIcon::Flag("DE".into()), "www.example.de".into())
        );
        assert_eq!(
            classify_sel_host("..localmachine", None),
            (RowIcon::Lan, "Local Machine".into())
        );
        assert_eq!(
            classify_sel_host("RTKGW.bwrouter", None),
            (RowIcon::Lan, "RTKGW.bwrouter".into())
        );
        assert_eq!(
            classify_sel_host("192.168.1.5", Some("LAN")),
            (RowIcon::Lan, "192.168.1.5".into())
        );
        assert_eq!(
            classify_sel_host("1.1.1.1", None),
            (RowIcon::Globe, "1.1.1.1".into())
        );
        assert_eq!(
            classify_sel_host("8.8.8.8", Some("ZZ")),
            (RowIcon::Globe, "8.8.8.8".into())
        );
    }

    #[test]
    fn y_axis_uses_single_speed_unit_without_trailing_zeros_or_top_clip() {
        // 1. 2 MB/s ceiling -> single MB/s unit, 4 clean ticks, no KB/s jump, no .00 noise
        let mb_ticks = compute_y_axis_ticks(2_000_000.0, SpeedUnit::BytesPerSec, 4);
        let mb_labels: Vec<&str> = mb_ticks.iter().map(|(_, s)| s.as_str()).collect();
        assert_eq!(mb_labels, vec!["0.5 MB/s", "1 MB/s", "1.5 MB/s", "2 MB/s"]);
        assert!((mb_ticks[0].0 - 500_000.0).abs() < 1e-6);
        assert!((mb_ticks[3].0 - 2_000_000.0).abs() < 1e-6);

        // 2. 2.5 MB/s ceiling in Bits/s (20 Mbps) -> clean 5/10/15/20 Mbps ticks
        let bit_ticks = compute_y_axis_ticks(2_500_000.0, SpeedUnit::BitsPerSec, 4);
        let bit_labels: Vec<&str> = bit_ticks.iter().map(|(_, s)| s.as_str()).collect();
        assert_eq!(bit_labels, vec!["5 Mbps", "10 Mbps", "15 Mbps", "20 Mbps"]);
        assert!((bit_ticks[3].0 - 2_500_000.0).abs() < 1e-6);

        // 3. Speed formatting in both units
        assert_eq!(fmt_speed(1_500_000.0, SpeedUnit::BytesPerSec), "1.50 MB/s");
        assert_eq!(fmt_speed(1_500_000.0, SpeedUnit::BitsPerSec), "12.00 Mbps");
        assert_eq!(fmt_speed(0.0, SpeedUnit::BitsPerSec), "0 bps");

        // 4. Top-border clip guard: tight top gridline places label below line; normal places above
        let (y_tight, align_tight) = y_label_pos(58.0, 50.0);
        assert_eq!(align_tight, egui::Align2::LEFT_TOP);
        assert!(y_tight > 58.0, "tight top label should sit below gridline");
        let (y_mid, align_mid) = y_label_pos(200.0, 50.0);
        assert_eq!(align_mid, egui::Align2::LEFT_BOTTOM);
        assert!(y_mid < 200.0, "normal label should sit above gridline");
    }

    #[test]
    fn pivot_normalizes_multi_second_buckets_to_bytes_per_sec() {
        let tr = TrafficData {
            tier: "traffic_60s".into(),
            from: 10_000.0 * 60.0,
            to: 10_005.0 * 60.0,
            rows: vec![
                (10_002.0 * 60.0, 0, 60_000_000.0, 12_000_000.0), // 60 MB down, 12 MB up in 60s -> 1 MB/s, 200 KB/s
            ],
            names: HashMap::new(),
        };
        let p = pivot(&tr, egui::Color32::WHITE, egui::Color32::WHITE);
        assert!((p.bucket - 60.0).abs() < 1e-6);
        assert!(
            (p.y_max - 1_000_000.0).abs() < 1.0,
            "expected y_max = 1_000_000 B/s, got {}",
            p.y_max
        );
        let peak_up = p.series[0].points.iter().map(|pt| pt[1]).fold(0.0_f64, f64::max);
        let peak_dn = p.series[1].points.iter().map(|pt| pt[1]).fold(0.0_f64, f64::max);
        assert!((peak_dn - 1_000_000.0).abs() < 1.0, "down peak = {}", peak_dn);
        assert!((peak_up - 200_000.0).abs() < 1.0, "up peak = {}", peak_up);
    }

    #[test]
    fn cumulative_series_accumulates_monotonically_and_stacks_download_and_upload() {
        // 5 buckets of 60s each: total download = 130 MB, total upload = 50 MB -> stacked total = 180 MB
        let bucket = 60.0_f64;
        let dn_bps = vec![
            [1000.0, 0.0],
            [1060.0, 50_000_000.0 / 60.0],
            [1120.0, 0.0],
            [1180.0, 80_000_000.0 / 60.0],
            [1240.0, 0.0],
        ];
        let up_bps = vec![
            [1000.0, 0.0],
            [1060.0, 20_000_000.0 / 60.0],
            [1120.0, 10_000_000.0 / 60.0],
            [1180.0, 20_000_000.0 / 60.0],
            [1240.0, 0.0],
        ];

        let (cum_dn, cum_tot, peak) =
            build_cumulative_series(&dn_bps, &up_bps, bucket, 1000.0, 1240.0);
        assert_eq!(cum_dn.len(), 5);
        assert_eq!(cum_tot.len(), 5);
        assert!((cum_dn.last().unwrap()[1] - 130_000_000.0).abs() < 1.0);
        assert!((cum_tot.last().unwrap()[1] - 180_000_000.0).abs() < 1.0);
        assert!((peak - 180_000_000.0).abs() < 1.0);

        // Strictly non-decreasing and total >= download at every point
        for i in 0..cum_dn.len() {
            assert!(cum_tot[i][1] >= cum_dn[i][1] - 1e-6);
            if i > 0 {
                assert!(cum_dn[i][1] >= cum_dn[i - 1][1] - 1e-6);
                assert!(cum_tot[i][1] >= cum_tot[i - 1][1] - 1e-6);
            }
        }

        // Monotonic smoothing must never dip downward (no Catmull-Rom overshoot)
        let sm = smooth_monotonic(&cum_tot, 64);
        assert!(sm.len() >= cum_tot.len());
        for w in sm.windows(2) {
            assert!(
                w[1][1] >= w[0][1] - 1e-6,
                "monotonic smoothing dipped: {} -> {}",
                w[0][1],
                w[1][1]
            );
        }
        assert!((sm.last().unwrap()[1] - 180_000_000.0).abs() < 1.0);
    }

    #[test]
    fn volume_y_axis_formats_clean_single_unit_ticks() {
        // 130 MB down + 50 MB up = 180 MB -> ceiling 200 MB -> 4 crisp MB ticks
        let top = compute_y_axis_volume_top(180_000_000.0, 4);
        assert!((top - 200_000_000.0).abs() < 1.0, "expected 200 MB top, got {}", top);
        let ticks = compute_y_axis_volume_ticks(top, 4);
        let labels: Vec<&str> = ticks.iter().map(|(_, s)| s.as_str()).collect();
        assert_eq!(labels, vec!["50 MB", "100 MB", "150 MB", "200 MB"]);

        // 1.6 GB -> ceiling 2 GB -> single GB unit, no MB jump
        let gb_top = compute_y_axis_volume_top(1_600_000_000.0, 4);
        assert!((gb_top - 2_000_000_000.0).abs() < 1.0, "expected 2 GB top, got {}", gb_top);
        let gb_ticks = compute_y_axis_volume_ticks(gb_top, 4);
        let gb_labels: Vec<&str> = gb_ticks.iter().map(|(_, s)| s.as_str()).collect();
        assert_eq!(gb_labels, vec!["0.5 GB", "1 GB", "1.5 GB", "2 GB"]);
    }

    #[test]
    fn all_six_themes_round_trip_prefs_and_have_distinct_curves() {
        let all = ThemeKind::all();
        assert_eq!(all.len(), 6);
        for k in all {
            assert_eq!(ThemeKind::from_pref(k.pref_str()), k);
            let th = Theme::for_kind(k);
            // Download (purple) and Upload must be clearly separated in RGB space
            let dr = (th.in_c.r() as i32 - th.out_c.r() as i32).abs();
            let dg = (th.in_c.g() as i32 - th.out_c.g() as i32).abs();
            let db = (th.in_c.b() as i32 - th.out_c.b() as i32).abs();
            assert!(
                dr + dg + db >= 140,
                "theme {:?} curves too close: in={:?} out={:?}",
                k,
                th.in_c,
                th.out_c
            );
        }
    }
}
