//! Falcon Launcher。Falcon Engine を使う人を支えるソフト(Rust + egui のデスクトップアプリ)。
//! する事: レンダリングの予約・手元の Blender の起動・描いた絵の一覧・アドオンの一覧。
//! しない事: Falcon Engine を取ってくること・ビルドすること(手順は Falcon Engine の docs/BUILD.md)。
//! 置き場は places.rs(~/.config/falcon-launcher/場所.tsv)。
mod addons;
mod page;
mod places;
mod queue;
mod scan;
mod shell;
mod start;
mod update;
mod video;

use eframe::egui;
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use scan::{Album, Build, Media};
use start::{BlendFile, StartTab};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

// ---------- 色(11-16 自前の色へ替えた) ----------
const BG: Color32 = Color32::from_rgb(0x1b, 0x1d, 0x21);
const PANEL: Color32 = Color32::from_rgb(0x1b, 0x1d, 0x21);
const CARD: Color32 = Color32::from_rgb(0x27, 0x29, 0x2e);
const CARD_HI: Color32 = Color32::from_rgb(0x33, 0x36, 0x3d);
const LINE: Color32 = Color32::from_rgb(0x30, 0x33, 0x39);
const TEXT: Color32 = Color32::from_rgb(0xec, 0xee, 0xf0);
const MUTED: Color32 = Color32::from_rgb(0xb0, 0xb6, 0xbf);
const FAINT: Color32 = Color32::from_rgb(0x86, 0x8c, 0x96);
const ACCENT: Color32 = Color32::from_rgb(0x1b, 0xd9, 0x6a);
const ACCENT_TEXT: Color32 = Color32::from_rgb(0x1b, 0xd9, 0x6a);
const ON_ACCENT: Color32 = Color32::from_rgb(0x00, 0x00, 0x00);
const ORANGE: Color32 = Color32::from_rgb(0xff, 0xa3, 0x47);
const LINK: Color32 = Color32::from_rgb(0x6c, 0xb0, 0xf7);
const OK: Color32 = Color32::from_rgb(0x5c, 0xd6, 0x9a);
const WARN: Color32 = Color32::from_rgb(0xf5, 0xb8, 0x4b);
const ERR: Color32 = Color32::from_rgb(0xf8, 0x71, 0x71);

// 絵の字(JetBrainsMono Nerd Font)
const I_GRID: &str = "\u{f00a}";
const I_LOG: &str = "\u{f120}";
const I_PLAY: &str = "\u{f04b}";
const I_FOLDER: &str = "\u{f07b}";
const I_REFRESH: &str = "\u{f021}";
const I_SEARCH: &str = "\u{f002}";
const I_CUBE: &str = "\u{f1b2}";
const I_MORE: &str = "\u{f142}";
const I_LEFT: &str = "\u{f053}";
const I_DOWN: &str = "\u{f078}";
const I_RIGHT: &str = "\u{f054}";
const I_FILTER: &str = "\u{f0b0}";
const I_EXT: &str = "\u{f08e}";
const I_HDD: &str = "\u{f0a0}";
const I_PICTURE: &str = "\u{f03e}";
const I_FILE: &str = "\u{f15b}";
/// レンダリングの一覧
const I_CAMERA: &str = "\u{f030}";
/// 割り当て(つまみの並び)
const I_SLIDERS: &str = "\u{f1de}";

const FONTS: [(&str, &str, bool, bool); 5] = [
    ("jbmono", "JetBrainsMonoNerdFont-Regular.ttf", false, true),
    ("inter", "Inter-Regular.ttf", true, false),
    ("plexjp", "IBMPlexSansJP-Regular.ttf", true, true),
    // 絵の字は Propo(字の幅に合わせた形)。無印は絵が字の幅より右へはみ出し、列の真ん中から 3〜5px 右にずれる
    // Noto を絵の字より先に置く(Inter・IBM Plex が無い PC で、英字が等幅の字体で出ないように)
    ("noto", "NotoSansCJK-Regular.ttc", true, true),
    ("nerd", "JetBrainsMonoNerdFontPropo-Regular.ttf", true, false),
];

const BOLD_FONTS: [(&str, &str); 2] = [
    ("inter-bold", "Inter-Bold.ttf"),
    ("plexjp-bold", "IBMPlexSansJP-Bold.ttf"),
];

pub fn tz_offset() -> i64 {
    static OFF: OnceLock<i64> = OnceLock::new();
    *OFF.get_or_init(|| {
        let s = Command::new("date").arg("+%z").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
        let sign = if s.starts_with('-') { -1 } else { 1 };
        let d: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
        let (h, m) = (d.get(0..2).and_then(|x| x.parse::<i64>().ok()).unwrap_or(9), d.get(2..4).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0));
        sign * (h * 3600 + m * 60)
    })
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// 「今日 14:20」「昨日 18:05」「11-06 16:32」
fn when(ts: i64) -> String {
    if ts <= 0 {
        return "-".into();
    }
    let off = tz_offset();
    let (l, n) = (ts + off, now() + off);
    let hm = format!("{:02}:{:02}", l.rem_euclid(86400) / 3600, l.rem_euclid(3600) / 60);
    match n.div_euclid(86400) - l.div_euclid(86400) {
        0 => format!("今日 {hm}"),
        1 => format!("昨日 {hm}"),
        _ => {
            let (_, m, d) = civil(l.div_euclid(86400));
            format!("{m:02}-{d:02} {hm}")
        }
    }
}

/// 「今日」「昨日」「3 日前」「2 か月前」
fn ago(ts: i64) -> String {
    if ts <= 0 {
        return "-".into();
    }
    let off = tz_offset();
    let days = (now() + off).div_euclid(86400) - (ts + off).div_euclid(86400);
    match days {
        ..=0 => "今日".into(),
        1 => "昨日".into(),
        2..=29 => format!("{days} 日前"),
        30..=364 => format!("{} か月前", days / 30),
        _ => format!("{} 年前", days / 365),
    }
}

fn gb(bytes: u64) -> String {
    format!("{:.2} GB", bytes as f64 / 1e9)
}

fn config_dir() -> PathBuf {
    places::config_dir()
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    /// ホーム(続きから・版・最近の絵)
    Dash,
    /// 版の頁
    Start,
    Renders,
    Queue,
    /// 設定
    Settings,
    /// アドオンがどの版に入っているか
    Addons,
}

enum Action {
    Launch(String),
    Folder(PathBuf),
}

/// レンダリング結果のまとめ方
#[derive(Clone, Copy, PartialEq)]
enum Group {
    /// 期間ごと(幅は Look::period)
    Period,
    Album,
    Scene,
}

/// 見え方の決まり(~/.config/falcon-launcher/表示.tsv)
#[derive(Clone, PartialEq)]
struct Look {
    group: Group,
    /// まとめる幅 0 1 週・1 2 週・2 1 か月・3 3 か月・4 半年・5 1 年
    period: u8,
    /// ギャラリーの横の枚数(0 は幅に合わせる)
    cols: u8,
}

impl Look {
    fn path() -> PathBuf {
        config_dir().join("表示.tsv")
    }

    fn load() -> Self {
        let mut l = Look { group: Group::Period, period: 2, cols: 0 };
        for line in std::fs::read_to_string(Self::path()).unwrap_or_default().lines() {
            let Some((k, v)) = line.split_once('\t') else { continue };
            match k {
                "まとめ方" => l.group = match v { "組" => Group::Album, "シーン" => Group::Scene, _ => Group::Period },
                "期間" => l.period = v.parse::<u8>().unwrap_or(2).min(5),
                "横の枚数" => l.cols = v.parse::<u8>().unwrap_or(0).min(12),
                _ => {}
            }
        }
        l
    }

    fn save(&self) {
        let _ = std::fs::create_dir_all(config_dir());
        let g = match self.group { Group::Period => "期間", Group::Album => "組", Group::Scene => "シーン" };
        let text = format!("# Falcon Launcher の見え方(ランチャーが書く)\nまとめ方\t{g}\n期間\t{}\n横の枚数\t{}\n", self.period, self.cols);
        let _ = std::fs::write(Self::path(), text);
    }
}

/// ライブラリの絵: 先読みする幅と、控えに残す幅(画面の高さの何枚分)
const PREFETCH_SCREENS: f32 = 1.0;
const KEEP_SCREENS: f32 = 3.0;

/// マウスのホイールとタッチパッドで動く量(egui のデフォルトの 1.4 倍)
const SCROLL_GAIN: f32 = 1.4;

struct App {
    view: View,
    /// 戻る・進む
    nav_back: Vec<shell::NavState>,
    nav_fwd: Vec<shell::NavState>,
    nav_last: Option<shell::NavState>,
    nav_jump: bool,
    /// .blend の探す欄と、版の絞り込み
    blend_query: String,
    blend_ver: Option<String>,
    /// レンダリング結果の並び・まとめ方・閉じた見出し
    render_old_first: bool,
    render_closed: HashSet<String>,
    /// 見え方(表示.tsv に残す)
    look: Look,
    /// アドオンの頁
    addons: Option<Arc<addons::Addons>>,
    addon_query: String,
    addon_show_disabled: bool,
    /// ライブラリの絵の控え(URI → 最後に残すと決めた回)と、最後にライブラリを描いた回
    gallery_tex: HashMap<String, u64>,
    gallery_drawn: u64,
    /// 拡大表示の動画の再生と、拡大表示で読んだ絵(閉じたら控えから外す)
    player: Option<video::Player>,
    lightbox_uri: Option<String>,
    /// 拡大表示の拡大(0 は全体に合わせる)・移動・見ている物・再生バーのドラッグ
    lb_zoom: f32,
    lb_pan: Vec2,
    lb_item: Option<PathBuf>,
    lb_scrub: Option<f64>,
    lb_scrub_at: Instant,
    /// ホームで選んでいるビルド・タブ・最近の .blend と、その小さな絵の係
    sel: String,
    start_tab: StartTab,
    blends: Option<Arc<Vec<BlendFile>>>,
    blend_tx: Sender<(PathBuf, PathBuf)>,
    blend_thumbs: Arc<Mutex<HashMap<PathBuf, Option<PathBuf>>>>,
    blend_asked: HashSet<PathBuf>,
    /// レンダリング予約と、その足す欄
    queue: queue::Runner,
    queue_input: String,
    /// ホームの「.blend のパスを貼る」欄
    path_paste: String,
    /// 一覧の探す欄・絞り込み(0 すべて 1 オン 2 オフ 3 まだ 4 済み)・選んだ行
    queue_query: String,
    queue_filter: u8,
    queue_sel: HashSet<u64>,
    /// 右の列で描き方を見ている行
    queue_focus: Option<u64>,
    /// ファイル構造で広げたフォルダと、読んだ中身
    fs_open: HashSet<PathBuf>,
    fs_cache: HashMap<PathBuf, Vec<(PathBuf, bool)>>,
    builds: Vec<Build>,
    running: HashSet<PathBuf>,
    last_light: Instant,
    disk: Option<(u64, u64)>,
    disk_rx: Option<Receiver<Option<(u64, u64)>>>,
    last_disk: Instant,
    scanned_at: i64,
    gallery: Arc<Vec<Album>>,
    gallery_rx: Option<Receiver<Vec<Album>>>,
    gallery_query: String,
    album_open: Option<PathBuf>,
    lightbox: Option<(Vec<Media>, usize, PathBuf)>,
    thumb_tx: Sender<(PathBuf, bool)>,
    thumb_done: Arc<Mutex<HashMap<PathBuf, Option<PathBuf>>>>,
    thumb_asked: HashSet<PathBuf>,
    /// 連番を動画にする係へ渡す口と、済んだ・できなかった物
    seq_tx: Sender<Media>,
    seq_done: Arc<Mutex<HashMap<PathBuf, bool>>>,
    seq_asked: HashSet<PathBuf>,
    /// 新しい版のお知らせ
    update: update::Watch,
    /// 設定の「場所を足す」の欄
    place_input: String,
    message: String,
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        let (thumb_tx, thumb_rx) = channel::<(PathBuf, bool)>();
        let thumb_rx = Arc::new(Mutex::new(thumb_rx));
        let thumb_done = Arc::new(Mutex::new(HashMap::new()));
        for _ in 0..2 {
            let (rx, done, ctx) = (thumb_rx.clone(), thumb_done.clone(), ctx.clone());
            std::thread::spawn(move || loop {
                let Ok((path, video)) = rx.lock().map_err(|_| ()).and_then(|r| r.recv().map_err(|_| ())) else { return };
                let t = scan::make_thumb(&path, video);
                if let Ok(mut d) = done.lock() {
                    d.insert(path, t);
                }
                ctx.request_repaint();
            });
        }
        // 連番を動画にする係は 1 本だけ(NVENC を並べない)
        let (seq_tx, seq_rx) = channel::<Media>();
        let seq_done = Arc::new(Mutex::new(HashMap::new()));
        {
            let (done, ctx) = (seq_done.clone(), ctx.clone());
            std::thread::spawn(move || {
                while let Ok(m) = seq_rx.recv() {
                    let ok = scan::encode_seq(&m);
                    if let Ok(mut d) = done.lock() {
                        d.insert(m.path.clone(), ok);
                    }
                    ctx.request_repaint();
                }
            });
        }
        // .blend の小さな絵の係(blender-thumbnailer を 1 本ずつ)
        let (blend_tx, blend_rx) = channel::<(PathBuf, PathBuf)>();
        let blend_thumbs = Arc::new(Mutex::new(HashMap::new()));
        {
            let (done, ctx) = (blend_thumbs.clone(), ctx.clone());
            std::thread::spawn(move || {
                while let Ok((tool, path)) = blend_rx.recv() {
                    let t = start::blend_thumb(&tool, &path);
                    if let Ok(mut d) = done.lock() {
                        d.insert(path, t);
                    }
                    ctx.request_repaint();
                }
            });
        }
        let mut app = Self {
            view: View::Dash,
            nav_back: vec![],
            nav_fwd: vec![],
            nav_last: None,
            nav_jump: false,
            blend_query: String::new(),
            blend_ver: None,
            render_old_first: false,
            render_closed: HashSet::new(),
            look: Look::load(),
            addons: None,
            addon_query: String::new(),
            addon_show_disabled: false,
            gallery_tex: HashMap::new(),
            gallery_drawn: 0,
            player: None,
            lightbox_uri: None,
            lb_zoom: 0.0,
            lb_pan: Vec2::ZERO,
            lb_item: None,
            lb_scrub: None,
            lb_scrub_at: Instant::now(),
            sel: "v5".into(),
            start_tab: StartTab::Blend,
            blends: None,
            blend_tx,
            blend_thumbs,
            blend_asked: HashSet::new(),
            queue: queue::Runner::new(ctx),
            queue_input: String::new(),
            path_paste: String::new(),
            queue_query: String::new(),
            queue_filter: 0,
            queue_sel: HashSet::new(),
            queue_focus: None,
            fs_open: HashSet::new(),
            fs_cache: HashMap::new(),
            builds: scan::builds(),
            running: scan::running_bins(),
            last_light: Instant::now(),
            disk: None,
            disk_rx: None,
            last_disk: Instant::now(),
            scanned_at: now(),
            gallery: Arc::new(vec![]),
            gallery_rx: None,
            gallery_query: String::new(),
            album_open: None,
            lightbox: None,
            thumb_tx,
            thumb_done,
            seq_tx,
            seq_done,
            seq_asked: HashSet::new(),
            thumb_asked: HashSet::new(),
            update: update::Watch::default(),
            place_input: String::new(),
            message: String::new(),
        };
        app.start_disk(ctx);
        app
    }

    /// 描いた絵を置くディスクの空き(背景の糸で)
    fn start_disk(&mut self, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // まだ無い場所は、在る一番近い親で見る
            let mut probe = PathBuf::from(&places::places().disk);
            while !probe.exists() && probe.pop() {}
            let _ = tx.send(scan::disk(&probe.display().to_string()));
            ctx.request_repaint();
        });
        self.disk_rx = Some(rx);
        self.last_disk = Instant::now();
    }

    fn poll(&mut self, ctx: &egui::Context) {
        self.update.poll(ctx);
        if let Some(d) = self.disk_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.disk = d;
            self.disk_rx = None;
        }
        if let Some(rx) = &self.gallery_rx {
            if let Ok(g) = rx.try_recv() {
                // まだ動画になっていない連番を、新しい組から順に係へ渡す
                for m in g.iter().flat_map(|a| a.items.iter()).filter(|m| !m.frames.is_empty() && !m.path.is_file()) {
                    if self.seq_asked.insert(m.path.clone()) {
                        let _ = self.seq_tx.send(m.clone());
                    }
                }
                self.gallery = Arc::new(g);
                self.gallery_rx = None;
            }
        }
        // 見回り: 手元の Blender と動いている物は 3 秒、ディスクの空きは 60 秒
        if self.last_light.elapsed() > Duration::from_secs(3) {
            self.rescan();
        }
        if self.disk_rx.is_none() && self.last_disk.elapsed() > Duration::from_secs(60) {
            self.start_disk(ctx);
        }
    }

    /// 手元の Blender と、動いている物を見直す
    fn rescan(&mut self) {
        self.builds = scan::builds();
        self.running = scan::running_bins();
        self.last_light = Instant::now();
        self.scanned_at = now();
    }

    fn refresh_all(&mut self, ctx: &egui::Context) {
        self.rescan();
        self.start_disk(ctx);
        self.blends = None;
        self.start_gallery(ctx);
    }

    fn apply(&mut self, actions: Vec<Action>) {
        for a in actions {
            match a {
                Action::Launch(k) => self.launch(&k),
                Action::Folder(d) => {
                    let _ = Command::new("xdg-open").arg(d).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
                }
            }
        }
    }

    fn launch(&mut self, key: &str) {
        let Some(b) = self.builds.iter().find(|b| b.key == key).cloned() else { return };
        let mut c = Command::new(&b.bin);
        c.envs(b.env.iter().cloned());
        self.spawn(c, &b.title);
    }

    fn is_running(&self, b: &Build) -> bool {
        !b.dir.as_os_str().is_empty() && self.running.iter().any(|p| p.starts_with(&b.dir))
    }

    fn spawn(&mut self, mut cmd: Command, name: &str) {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        self.message = match cmd.spawn() {
            Ok(_) => format!("{name} を起こしました"),
            Err(e) => format!("{name} を起こせませんでした: {e}"),
        };
    }

}

// ---------- 描画の部品 ----------

fn hue_color(key: &str, light: f32) -> Color32 {
    let h = key.bytes().fold(2166136261u32, |a, b| (a ^ b as u32).wrapping_mul(16777619));
    let hue = (h % 360) as f32 / 360.0;
    // 色合いはシンプルに: 色相は使わず、灰色の濃さだけを少し変える
    let _ = hue;
    Color32::from_gray((0x33 as f32 + light * 40.0 + (h % 12) as f32) as u8)
}

/// 決めた場所いっぱいに置く(ボタン用)
fn place_fill(ui: &mut egui::Ui, rect: Rect, enabled: bool, widget: impl egui::Widget) -> egui::Response {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
    if !enabled {
        child.disable();
    }
    child.add_sized(rect.size(), widget)
}

fn button(text: RichText, primary: bool) -> egui::Button<'static> {
    let b = egui::Button::new(text).corner_radius(CornerRadius::same(6));
    if primary { b.fill(ACCENT).stroke(Stroke::NONE) } else { b.fill(CARD_HI).stroke(Stroke::new(1.0, LINE)) }
}

impl App {

}

impl eframe::App for App {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        for e in &mut raw.events {
            // ctrl を押しながらの拡大には掛けない
            if let egui::Event::MouseWheel { delta, modifiers, .. } = e {
                if !modifiers.command {
                    *delta *= SCROLL_GAIN;
                }
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        // この前の回にライブラリを描いていなければ、ライブラリの絵を控えから全部外す
        if !self.gallery_tex.is_empty() && ctx.cumulative_frame_nr() > self.gallery_drawn + 1 {
            for (u, _) in self.gallery_tex.drain() {
                ctx.forget_image(&u);
            }
        }
        // アドオンから届いた物を棚へ
        let cur = self.cur_build();
        let (added, removed) = self.queue.sync_inbox(&self.builds, cur.as_ref());
        if added > 0 {
            self.message = format!("Blender から {added} 件がレンダリングの一覧に登録されました");
        }
        if removed > 0 {
            self.message = format!("Blender でチェックを外された {removed} 件を、一覧から外しました");
        }
        // 進めるスイッチが入っていれば、描ける物を描き始める
        if self.queue.settings().run && !self.queue.is_running() {
            self.queue.kick(self.builds.clone(), ctx.clone());
        }
        ctx.request_repaint_after(Duration::from_secs(1));
        // 外枠: 上の帯・左の細い列・真ん中と右の列
        self.track_history();
        egui::Panel::top("top").exact_size(shell::TOP_H).resizable(false).frame(egui::Frame::new().fill(shell::OUTER).inner_margin(egui::Margin::symmetric(10, 0))).show(ui, |ui| self.top_bar(ui, &ctx));
        egui::Panel::left("rail").exact_size(shell::RAIL_W).resizable(false).frame(egui::Frame::new().fill(shell::OUTER)).show(ui, |ui| self.rail(ui));
        egui::CentralPanel::default().frame(egui::Frame::new().fill(shell::OUTER)).show(ui, |ui| self.main_area(ui, &ctx));
        self.lightbox_modal(&ctx);
    }
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let (mut prop, mut mono) = (vec![], vec![]);
    // 字体はファイルの名前で探す(places::find_font: 場所.tsv の fonts → ~/.local/share/falcon-launcher/fonts → ~/.local/share/fonts → /usr/share/fonts)。
    // 無い物は飛ばし、egui の字体(英字だけ)で出す
    for (name, file, p, m) in FONTS {
        let Some(bytes) = places::find_font(file).and_then(|path| std::fs::read(path).ok()) else { continue };
        fonts.font_data.insert(name.into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
        if p {
            prop.push(name.to_string());
        }
        if m {
            mono.push(name.to_string());
        }
    }
    for (fam, mine) in [(egui::FontFamily::Proportional, prop), (egui::FontFamily::Monospace, mono)] {
        fonts.families.entry(fam).or_default().splice(0..0, mine);
    }
    let mut bold = vec![];
    for (name, file) in BOLD_FONTS {
        let Some(bytes) = places::find_font(file).and_then(|path| std::fs::read(path).ok()) else { continue };
        fonts.font_data.insert(name.into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
        bold.push(name.to_string());
    }
    let prop_all = fonts.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default();
    bold.extend(prop_all);
    fonts.families.insert(egui::FontFamily::Name("bold".into()), bold);
    ctx.set_fonts(fonts);
}

fn setup_style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.window_stroke = Stroke::new(1.0, LINE);
    v.extreme_bg_color = CARD;
    v.faint_bg_color = Color32::from_rgb(0x14, 0x17, 0x1d);
    v.weak_text_color = Some(MUTED);
    v.hyperlink_color = ACCENT_TEXT;
    v.selection.bg_fill = ACCENT.gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0, ACCENT_TEXT);
    v.window_corner_radius = CornerRadius::same(10);
    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    for (s, bg, stroke) in [(&mut w.inactive, CARD, LINE), (&mut w.hovered, CARD_HI, Color32::from_rgb(0x3a, 0x40, 0x4b)), (&mut w.active, CARD_HI, ACCENT)] {
        s.bg_fill = bg;
        s.weak_bg_fill = bg;
        s.bg_stroke = Stroke::new(1.0, stroke);
        s.fg_stroke = Stroke::new(1.0, TEXT);
        s.corner_radius = CornerRadius::same(6);
    }
    w.open = w.active;
    ctx.set_visuals(v);
    ctx.all_styles_mut(|st| {
        st.spacing.button_padding = egui::vec2(12.0, 6.0);
        st.spacing.item_spacing = egui::vec2(8.0, 6.0);
        st.spacing.interact_size.y = 30.0;
    });
}

fn main() -> eframe::Result<()> {
    // WAYLAND_DISPLAY の口が無い時(ai-display は X11 へ落とすため偽の名前を入れる)は X11 で開く
    if let Ok(w) = std::env::var("WAYLAND_DISPLAY") {
        let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_default();
        if !Path::new(&dir).join(&w).exists() {
            std::env::remove_var("WAYLAND_DISPLAY");
        }
    }
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Falcon Launcher").with_app_id("falcon-launcher").with_inner_size([1680.0, 980.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Falcon Launcher",
        opts,
        Box::new(|cc| {
            setup_fonts(&cc.egui_ctx);
            setup_style(&cc.egui_ctx);
            egui_extras::install_image_loaders(&cc.egui_ctx);
            Ok(Box::new(App::new(&cc.egui_ctx)))
        }),
    )
}
