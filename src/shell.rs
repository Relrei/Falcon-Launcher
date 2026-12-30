//! 外枠(2026-11-16)。
//! 並べ方: 左に細いアイコンの列(頁と版)、上に戻る・進むと今いる所、
//! 右に「使う版・最近開いたファイル」の列、真ん中に版ごとの頁(タブ・探す欄・行の一覧)。
//! 色・ロゴ・絵・コードはどれも自前。

use super::*;
use super::page::{bold, elide};
use queue::JobState;

mod render_panel;

pub(super) const RAIL_W: f32 = 68.0;
/// ホームの並ぶ物の間と、段落の前の間(測ってそろえた)
const DASH_GAP: f32 = 12.0;
const DASH_SECTION: f32 = 40.0;
pub(super) const TOP_H: f32 = 50.0;
const RIGHT_W: f32 = 300.0;
/// 外側(左の列と上の帯)。中身の面(BG)より一段暗い
pub(super) const OUTER: Color32 = Color32::from_rgb(0x16, 0x18, 0x1c);

const I_HOME: &str = "\u{f015}";
const I_GEAR: &str = "\u{f013}";
const I_TASKS: &str = "\u{f0ae}";
const I_SORT: &str = "\u{f0dc}";
const I_UP: &str = "\u{f077}";
const I_DOWNLOAD: &str = "\u{f019}";

/// 戻る・進むで覚える所
pub(super) type NavState = (View, String, StartTab);

/// Falcon Engine のビルドの手順(ランチャーはビルドをしないので、案内だけ)
const BUILD_DOC: &str = "https://github.com/Relrei/Falcon-Engine/blob/main/docs/BUILD.md";

fn open_url(url: &str) {
    let _ = Command::new("xdg-open").arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

/// 丸みのある普通のボタン
fn soft_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.into()).font(bold(13.5)).color(TEXT)).fill(CARD).stroke(Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(10)).min_size(Vec2::new(0.0, 36.0))
}

/// 色の付いた主なボタン
fn accent_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.into()).font(bold(13.5)).color(ON_ACCENT)).fill(ACCENT).stroke(Stroke::NONE).corner_radius(CornerRadius::same(10)).min_size(Vec2::new(0.0, 36.0))
}

/// 行の中の小さな「開く」(薄い色に縁)
fn row_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.into()).font(bold(13.0)).color(ACCENT_TEXT)).fill(ACCENT.gamma_multiply(0.12)).stroke(Stroke::new(1.0, ACCENT.gamma_multiply(0.7))).corner_radius(CornerRadius::same(9)).min_size(Vec2::new(0.0, 32.0))
}

/// 探す欄(虫めがね付きの横長の箱)
fn search_box(ui: &mut egui::Ui, text: &mut String, hint: &str, w: f32) -> egui::Response {
    egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
        ui.set_width(w - 24.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{I_SEARCH} ")).size(13.0).color(FAINT));
            ui.add(egui::TextEdit::singleline(text).hint_text(hint).frame(egui::Frame::NONE).margin(egui::Margin::symmetric(0, 3)).desired_width(f32::INFINITY))
        })
        .inner
    })
    .inner
}

/// 版の印(Falcon は色の箱に立方体、公式は橙に B)
fn paint_build_icon(ui: &egui::Ui, r: Rect, b: &Build, radius: u8) {
    let falcon = !b.official;
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(radius), CARD_HI);
    p.text(r.center(), Align2::CENTER_CENTER, if falcon { I_CUBE } else { "B" }, if falcon { FontId::proportional(r.height() * 0.45) } else { bold(r.height() * 0.45) }, if falcon { ACCENT } else { ORANGE });
}

/// 見出し(右に「すべて」などの字のボタン)。押されたら true
fn heading(ui: &mut egui::Ui, title: &str, n: usize, more: &str) -> bool {
    let mut hit = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(bold(17.0)).color(TEXT));
        if n > 0 {
            ui.label(RichText::new(n.to_string()).size(13.0).color(FAINT));
        }
        if !more.is_empty() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                hit = ui.add(egui::Button::new(RichText::new(more).size(12.5).color(MUTED)).frame(false)).clicked();
            });
        }
    });
    hit
}

/// 月の見出し(今月・先月・2026 年 9 月)
fn month_label(ts: i64) -> (i64, String) {
    let ym = |t: i64| {
        let (y, m, _) = civil((t + tz_offset()).div_euclid(86400));
        (y, m)
    };
    let (y, m) = ym(ts);
    let (ny, nm) = ym(now());
    let key = y * 12 + m;
    let label = if key == ny * 12 + nm {
        "今月".to_string()
    } else if key == ny * 12 + nm - 1 {
        "先月".to_string()
    } else {
        format!("{y} 年 {m} 月")
    };
    (key, label)
}

/// まとめる幅の名前(Look::period の順)
const PERIODS: [&str; 6] = ["1 週間", "2 週間", "1 か月", "3 か月", "半年", "1 年"];

/// 期間の見出し(1 週間〜1 年)。週は月曜から
fn period_label(ts: i64, step: u8) -> (i64, String) {
    let off = tz_offset();
    let day = (ts + off).div_euclid(86400);
    let today = (now() + off).div_euclid(86400);
    let (y, m, _) = civil(day);
    let (ny, _, _) = civil(today);
    let span = |a: i64, b: i64| {
        let ((y1, m1, d1), (y2, m2, d2)) = (civil(a), civil(b));
        let year = if y1 == ny { String::new() } else { format!("{y1} 年 ") };
        if y1 == y2 && m1 == m2 {
            format!("{year}{m1} 月 {d1}〜{d2} 日")
        } else if y1 == y2 {
            format!("{year}{m1} 月 {d1} 日〜{m2} 月 {d2} 日")
        } else {
            format!("{y1} 年 {m1} 月 {d1} 日〜{y2} 年 {m2} 月 {d2} 日")
        }
    };
    match step {
        0 | 1 => {
            let n = if step == 0 { 7 } else { 14 };
            let k = (day + 3).div_euclid(n);
            let now_k = (today + 3).div_euclid(n);
            let start = k * n - 3;
            let range = span(start, start + n - 1);
            let label = match (n, now_k - k) {
                (7, 0) => format!("今週({range})"),
                (7, 1) => format!("先週({range})"),
                (_, 0) => format!("{range}(今)"),
                _ => range,
            };
            (k, label)
        }
        2 => month_label(ts),
        3 => {
            let q = (m - 1) / 3;
            (y * 4 + q, format!("{y} 年 {}〜{} 月", q * 3 + 1, q * 3 + 3))
        }
        4 => {
            let h = (m - 1) / 6;
            (y * 2 + h, format!("{y} 年 {}", if h == 0 { "前半(1〜6 月)" } else { "後半(7〜12 月)" }))
        }
        _ => (y, if y == ny { format!("今年({y} 年)") } else { format!("{y} 年") }),
    }
}

/// 名前を比べやすくする(小文字・区切りを空白に)
fn norm(s: &str) -> String {
    s.to_lowercase().replace(['_', '-', '.'], " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// .blend の名前からシーンの語を取る(pavillon_barcelone_v1.2 → pavillon・lone-monk_cycles… → lone monk)
fn scene_word(stem: &str) -> Option<String> {
    const GENERIC: [&str; 12] = ["scene", "test", "untitled", "blender", "demo", "render", "basic", "sample", "simple", "startup", "splash", "new"];
    let words: Vec<String> = norm(stem.trim_end_matches(".blend")).split(' ').filter(|w| !w.is_empty()).map(str::to_string).collect();
    let first = words.first()?;
    if GENERIC.contains(&first.as_str()) || first.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if first.chars().count() >= 5 || !first.is_ascii() {
        return Some(first.clone());
    }
    let second = words.get(1).filter(|w| !w.chars().all(|c| c.is_ascii_digit()) && !w.starts_with('v'))?;
    Some(format!("{first} {second}"))
}

/// 見出しの名前(先頭を大文字に)
fn scene_title(word: &str) -> String {
    word.split(' ').map(|w| {
        let mut c = w.chars();
        c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
    }).collect::<Vec<_>>().join(" ")
}

const NO_SCENE: &str = "シーン不明";

/// .blend の行で押された物
enum BlendHit {
    Open(PathBuf),
    Queue(PathBuf),
    Folder(PathBuf),
}

impl App {
    // ---------- 戻る・進む ----------

    pub(super) fn track_history(&mut self) {
        let now = (self.view, self.sel.clone(), self.start_tab);
        match &self.nav_last {
            Some(last) if *last != now => {
                if !self.nav_jump {
                    self.nav_back.push(last.clone());
                    self.nav_fwd.clear();
                    if self.nav_back.len() > 100 {
                        self.nav_back.remove(0);
                    }
                }
                self.nav_jump = false;
                self.nav_last = Some(now);
            }
            None => self.nav_last = Some(now),
            _ => self.nav_jump = false,
        }
    }

    fn restore(&mut self, s: NavState) {
        self.view = s.0;
        self.sel = s.1;
        self.start_tab = s.2;
        self.album_open = None;
        self.nav_jump = true;
    }

    fn go_back(&mut self) {
        if let Some(s) = self.nav_back.pop() {
            if let Some(cur) = self.nav_last.clone() {
                self.nav_fwd.push(cur);
            }
            self.restore(s);
        }
    }

    fn go_fwd(&mut self) {
        if let Some(s) = self.nav_fwd.pop() {
            if let Some(cur) = self.nav_last.clone() {
                self.nav_back.push(cur);
            }
            self.restore(s);
        }
    }

    fn goto(&mut self, view: View) {
        self.view = view;
        self.album_open = None;
        if view == View::Addons {
            // 開くたびに読み直す(入れたり消したりした後に古いまま出さない)
            self.addons = None;
        }
    }

    /// 版の頁を開く(tab が None なら今のタブのまま)
    pub(super) fn open_version(&mut self, key: &str, tab: Option<StartTab>) {
        self.sel = key.to_string();
        if let Some(t) = tab {
            self.start_tab = t;
        }
        self.album_open = None;
        self.view = View::Start;
    }

    // ---------- 上の帯 ----------

    fn here(&self) -> (&'static str, String) {
        match self.view {
            View::Dash => (I_HOME, "ホーム".into()),
            View::Start => (I_CUBE, self.cur_build().map(|b| b.title).unwrap_or_default()),
            View::Renders => (I_PICTURE, "ライブラリ".into()),
            View::Queue => (I_CAMERA, "レンダリングの一覧".into()),
            View::Settings => (I_GEAR, "設定".into()),
            View::Addons => (I_FOLDER, "アドオン".into()),
        }
    }

    pub(super) fn top_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let pill = |ui: &mut egui::Ui, dot: Color32, text: String| -> egui::Response {
            let mut job = egui::text::LayoutJob::default();
            job.append("● ", 0.0, egui::TextFormat { font_id: FontId::proportional(10.0), color: dot, valign: egui::Align::Center, ..Default::default() });
            job.append(&text, 0.0, egui::TextFormat { font_id: FontId::proportional(12.5), color: MUTED, valign: egui::Align::Center, ..Default::default() });
            ui.add(egui::Button::new(job).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(15)).min_size(Vec2::new(0.0, 30.0)))
        };
        ui.horizontal_centered(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let r = egui::Button::new(RichText::new(I_REFRESH).size(13.0).color(MUTED)).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(15)).min_size(Vec2::splat(30.0));
                if ui.add(r).on_hover_text("見回す(Blender・絵・ファイルを読み直す)").clicked() {
                    self.refresh_all(ctx);
                }
                // 起動中の Blender
                let n = self.running.len();
                let text = if n == 0 { "起動中の Blender なし".to_string() } else { format!("Blender が {n} つ起動中") };
                pill(ui, if n == 0 { FAINT } else { OK }, text);
                // 描いている物
                if let Some(j) = self.queue.snapshot().into_iter().find(|j| matches!(j.state, JobState::Running | JobState::Paused)) {
                    let c = if j.state == JobState::Paused { WARN } else { ACCENT };
                    if pill(ui, c, match j.remaining_text() { Some(eta) => format!("{} を描いています · {} 枚 · {eta}", j.name(), j.done_frames()), None => format!("{} を描いています · {} 枚", j.name(), j.done_frames()) }).on_hover_text("レンダリングの一覧を開く").clicked() {
                        self.goto(View::Queue);
                    }
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.add_space(6.0);
                    let (ir, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                    ui.painter().rect_filled(ir, CornerRadius::same(7), ACCENT);
                    ui.painter().text(ir.center(), Align2::CENTER_CENTER, I_CUBE, FontId::proportional(14.0), ON_ACCENT);
                    ui.label(RichText::new("Falcon Launcher").font(bold(18.0)).color(TEXT));
                    ui.add_space(8.0);
                    for back in [true, false] {
                        let can = if back { !self.nav_back.is_empty() } else { !self.nav_fwd.is_empty() };
                        let b = egui::Button::new(RichText::new(if back { I_LEFT } else { I_RIGHT }).size(10.5).color(if can { TEXT } else { FAINT })).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(14)).min_size(Vec2::splat(28.0));
                        if ui.add_enabled(can, b).on_hover_text(if back { "戻る" } else { "進む" }).clicked() {
                            if back {
                                self.go_back();
                            } else {
                                self.go_fwd();
                            }
                        }
                    }
                    ui.add_space(6.0);
                    let (icon, text) = self.here();
                    ui.label(RichText::new(format!("{icon} ")).size(14.0).color(MUTED));
                    ui.label(RichText::new(text).font(bold(14.5)).color(TEXT));
                    if !self.message.is_empty() {
                        ui.add_space(10.0);
                        ui.add(egui::Label::new(RichText::new(&self.message).size(12.0).color(FAINT)).truncate()).on_hover_text(&self.message);
                    }
                });
            });
        });
    }

    // ---------- 左の細い列 ----------

    fn rail_button(ui: &mut egui::Ui, icon: &str, on: bool, dot: bool) -> egui::Response {
        let (r, resp) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::click());
        let p = ui.painter();
        if on {
            p.circle_filled(r.center(), 23.0, ACCENT.gamma_multiply(0.18));
        } else if resp.hovered() {
            p.circle_filled(r.center(), 23.0, CARD_HI);
        }
        p.text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(18.0), if on { ACCENT_TEXT } else { MUTED });
        if dot {
            p.circle_filled(r.right_top() + Vec2::new(-9.0, 9.0), 4.0, ACCENT);
        }
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    pub(super) fn rail(&mut self, ui: &mut egui::Ui) {
        let mut open = None;
        let mut go = None;
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.add_space(10.0);
            let items = [(View::Dash, I_HOME, "ホーム"), (View::Renders, I_PICTURE, "ライブラリ(レンダリング結果)"), (View::Queue, I_CAMERA, "レンダリングの一覧"), (View::Addons, I_FOLDER, "アドオン(どの版に入っているか)")];
            for (view, icon, tip) in items {
                let dot = view == View::Queue && self.queue.is_running();
                if Self::rail_button(ui, icon, self.view == view, dot).on_hover_text(tip).clicked() {
                    go = Some(view);
                }
            }
            ui.add_space(4.0);
            let (lr, _) = ui.allocate_exact_size(Vec2::new(32.0, 1.0), Sense::hover());
            ui.painter().rect_filled(lr, CornerRadius::ZERO, LINE);
            ui.add_space(4.0);
            // 版の列
            for (_, list) in self.start_groups() {
                for b in list {
                    let (r, resp) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::click());
                    let on = self.view == View::Start && self.sel == b.key;
                    if on {
                        ui.painter().circle_filled(r.center(), 23.0, ACCENT.gamma_multiply(0.18));
                    } else if resp.hovered() {
                        ui.painter().circle_filled(r.center(), 23.0, CARD_HI);
                    }
                    paint_build_icon(ui, Rect::from_center_size(r.center(), Vec2::splat(32.0)), &b, 8);
                    if self.is_running(&b) {
                        ui.painter().circle_filled(r.right_bottom() - Vec2::new(9.0, 9.0), 4.5, OK);
                    }
                    let (_, state) = self.state_of(&b);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{}  ·  {state}", b.title)).clicked() {
                        open = Some(b.key.clone());
                    }
                }
            }
        });
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
            ui.add_space(12.0);
            // 設定
            if Self::rail_button(ui, I_GEAR, self.view == View::Settings, false).on_hover_text("設定").clicked() {
                go = Some(View::Settings);
            }
        });
        if let Some(k) = open {
            self.open_version(&k, None);
        }
        if let Some(v) = go {
            self.goto(v);
        }
    }

    // ---------- 真ん中と右の列 ----------

    pub(super) fn main_area(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let full = ui.max_rect();
        let p = ui.painter();
        let cr = CornerRadius { nw: 16, ne: 0, sw: 0, se: 0 };
        p.rect_filled(full, cr, BG);
        p.rect_stroke(full, cr, Stroke::new(1.0, LINE), StrokeKind::Inside);
        let right = Rect::from_min_max(Pos2::new(full.right() - RIGHT_W, full.top()), full.max);
        let content = Rect::from_min_max(full.min, Pos2::new(right.left(), full.bottom()));
        p.rect_filled(Rect::from_min_size(right.min, Vec2::new(1.0, right.height())), CornerRadius::ZERO, LINE);
        let mut cui = ui.new_child(egui::UiBuilder::new().id_salt("content").max_rect(content.shrink(1.0)).layout(egui::Layout::top_down(egui::Align::Min)));
        cui.set_clip_rect(content.shrink(1.0));
        match self.view {
            View::Dash => self.dash_page(&mut cui, ctx),
            View::Start => self.version_page(&mut cui, ctx),
            View::Renders => {
                Self::page_scroll(&mut cui, "renders", |ui, w| {
                    ui.label(RichText::new("ライブラリ").font(bold(24.0)).color(TEXT));
                    ui.add_space(12.0);
                    self.renders_grid(ui, None, w);
                });
            }
            View::Queue => {
                Self::page_scroll(&mut cui, "queue", |ui, w| {
                    ui.label(RichText::new("レンダリングの一覧").font(bold(24.0)).color(TEXT));
                    ui.add_space(12.0);
                    self.queue_page(ui, w, ctx);
                });
            }
            View::Settings => {
                Self::page_scroll(&mut cui, "settings", |ui, w| self.settings_page(ui, w, ctx));
            }
            View::Addons => {
                Self::page_scroll(&mut cui, "addons", |ui, w| self.addons_page(ui, w));
            }
        }
        let inner = Rect::from_min_max(right.min + Vec2::new(16.0, 0.0), right.max - Vec2::new(14.0, 0.0));
        let mut rui = ui.new_child(egui::UiBuilder::new().id_salt("right").max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
        rui.set_clip_rect(right);
        self.right_panel(&mut rui, ctx);
    }

    /// 真ん中の頁(縦に流れる)。w は中身の幅
    fn page_scroll(ui: &mut egui::Ui, salt: impl std::hash::Hash + std::fmt::Debug, add: impl FnOnce(&mut egui::Ui, f32)) {
        egui::ScrollArea::vertical().id_salt(salt).auto_shrink(false).show(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin { left: 24, right: 24, top: 22, bottom: 40 }).show(ui, |ui| {
                let w = ui.available_width();
                ui.set_width(w);
                add(ui, w);
            });
        });
    }

    fn right_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.view == View::Queue {
            // レンダリングの一覧では、右の列を選んだシーンの描き方にする
            self.render_panel(ui);
            return;
        }
        let cur = self.cur_build();
        let mut pick = None;
        let mut open = None;
        let mut go_tab = None;
        egui::ScrollArea::vertical().id_salt("right").auto_shrink(false).show(ui, |ui| {
            // 縦の送り棒の分を空ける
            let w = ui.available_width() - 14.0;
            ui.set_max_width(w);
            ui.add_space(16.0);
            // 使う版
            ui.label(RichText::new("使う版").font(bold(15.0)).color(TEXT));
            ui.add_space(6.0);
            if let Some(b) = &cur {
                let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 56.0), Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                let p = ui.painter();
                p.rect_filled(r, CornerRadius::same(12), if resp.hovered() { CARD_HI } else { CARD });
                p.rect_stroke(r, CornerRadius::same(12), Stroke::new(1.0, LINE), StrokeKind::Inside);
                paint_build_icon(ui, Rect::from_min_size(r.min + Vec2::new(10.0, 10.0), Vec2::splat(36.0)), b, 9);
                let x = r.left() + 56.0;
                let p = ui.painter();
                p.galley(Pos2::new(x, r.top() + 9.0), elide(ui, &b.title, bold(14.0), TEXT, r.right() - x - 34.0), TEXT);
                let (dot, state) = self.state_of(b);
                p.circle_filled(Pos2::new(x + 3.5, r.top() + 38.0), 3.5, dot);
                p.text(Pos2::new(x + 12.0, r.top() + 38.0), Align2::LEFT_CENTER, state, FontId::proportional(11.5), MUTED);
                p.text(Pos2::new(r.right() - 18.0, r.center().y), Align2::CENTER_CENTER, I_DOWN, FontId::proportional(11.0), MUTED);
                let groups = self.start_groups();
                egui::Popup::menu(&resp).show(|ui| {
                    ui.set_min_width(260.0);
                    egui::ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
                        for (head, list) in &groups {
                            ui.label(RichText::new(*head).size(11.0).color(FAINT));
                            for x in list {
                                if ui.selectable_label(x.key == b.key, &x.title).clicked() {
                                    pick = Some(x.key.clone());
                                    ui.close();
                                }
                            }
                            ui.add_space(4.0);
                        }
                    });
                });
                ui.add_space(4.0);
                ui.label(RichText::new(".blend を開く時と、レンダリングの一覧へ足す時に使います").size(11.0).color(FAINT));
            }
            Self::right_line(ui, w);
            // 最近開いたファイル
            ui.horizontal(|ui| {
                ui.label(RichText::new("最近開いたファイル").font(bold(15.0)).color(TEXT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new("すべて").size(12.0).color(ACCENT_TEXT)).frame(false)).clicked() {
                        go_tab = Some(StartTab::Blend);
                    }
                });
            });
            ui.add_space(4.0);
            if self.blends.is_none() {
                self.blends = Some(Arc::new(start::recent_blends()));
            }
            let recent = self.blends.clone().unwrap_or_default();
            if recent.is_empty() {
                ui.label(RichText::new("まだありません").size(12.0).color(FAINT));
            }
            for f in recent.iter().take(6) {
                let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 42.0), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(r, CornerRadius::same(8), CARD);
                }
                let tr = Rect::from_min_size(r.left_top() + Vec2::new(4.0, 5.0), Vec2::new(32.0, 32.0));
                match self.blend_thumb_of(&f.path) {
                    Some(t) => egui::Image::new(format!("file://{}", t.display())).corner_radius(CornerRadius::same(6)).paint_at(ui, tr),
                    None => {
                        ui.painter().rect_filled(tr, CornerRadius::same(6), hue_color(&f.path.display().to_string(), 0.2));
                    }
                }
                let x = tr.right() + 10.0;
                let name = f.path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let p = ui.painter();
                p.galley(Pos2::new(x, r.top() + 5.0), elide(ui, &name, FontId::proportional(12.5), TEXT, r.right() - x - 4.0), TEXT);
                p.text(Pos2::new(x, r.top() + 30.0), Align2::LEFT_CENTER, ago(f.ts), FontId::proportional(10.5), FAINT);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{}\n押すと使う版で開きます", f.path.display())).clicked() {
                    open = Some(f.path.clone());
                }
            }
            Self::right_line(ui, w);
            if let Some((avail, size)) = self.disk {
                let name = crate::places::places().disk_label.clone();
                ui.label(RichText::new(format!("{name}空き {} / {}", gb(avail), gb(size))).size(11.0).color(FAINT));
            }
            ui.label(RichText::new(format!("最後の見回り {}  ·  Falcon Launcher {}", when(self.scanned_at), env!("CARGO_PKG_VERSION"))).size(11.0).color(FAINT));
            ui.add_space(16.0);
        });
        if let Some(k) = pick {
            self.sel = k;
        }
        if let Some(p) = open {
            self.open_blend(&p);
        }
        if let Some(t) = go_tab {
            if let Some(b) = &cur {
                self.open_version(&b.key, Some(t));
            }
        }
        let _ = ctx;
    }

    /// 新しい版がある時の札(ホームの上)。押すとリリースの頁を開く
    fn update_banner(&self, ui: &mut egui::Ui) {
        let Some((latest, mine, page)) = self.update.notice(&self.builds) else { return };
        egui::Frame::new().fill(ACCENT.gamma_multiply(0.10)).stroke(Stroke::new(1.0, ACCENT.gamma_multiply(0.6))).corner_radius(CornerRadius::same(12)).inner_margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(I_DOWNLOAD).size(15.0).color(ACCENT_TEXT));
                ui.label(RichText::new(format!("Falcon Engine の新しい版 {latest} があります(今は {mine})")).font(bold(14.0)).color(TEXT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(row_button("リリースの頁を開く")).on_hover_text(&page).clicked() {
                        open_url(&page);
                    }
                });
            });
        });
        ui.add_space(14.0);
    }

    fn right_line(ui: &mut egui::Ui, w: f32) {
        ui.add_space(14.0);
        let (r, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
        ui.painter().rect_filled(r, CornerRadius::ZERO, LINE);
        ui.add_space(14.0);
    }

    // ---------- ホーム ----------

    fn dash_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.gallery.is_empty() && self.gallery_rx.is_none() {
            self.start_gallery(ctx);
        }
        if self.blends.is_none() {
            self.blends = Some(Arc::new(start::recent_blends()));
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if let Some(p) = dropped.into_iter().find(|p| p.extension().is_some_and(|e| e == "blend")) {
            self.path_paste = p.display().to_string();
        }
        let mut hits = vec![];
        let mut actions = vec![];
        let mut open_ver = None;
        let mut go = None;
        Self::page_scroll(ui, "dash", |ui, w| {
            // 間は測ってそろえる:
            // 並ぶ物の間はどこも DASH_GAP、段落の前はどこも DASH_SECTION。egui が足す item_spacing.y を引いて足す
            let sy = ui.spacing().item_spacing.y;
            let row_gap = DASH_GAP - sy;
            let section = DASH_SECTION - DASH_GAP;
            self.update_banner(ui);
            // 新しく起動する所
            if let Some(b) = self.cur_build() {
                self.launch_block(ui, &b, &mut actions);
            }
            ui.add_space(row_gap + section);
            // 続きから
            heading(ui, "続きから", 0, "");
            ui.add_space(8.0);
            let recent = self.blends.clone().unwrap_or_default();
            if recent.is_empty() {
                ui.label(RichText::new("最近開いた .blend がありません。").color(FAINT));
            }
            for f in recent.iter().take(5) {
                if let Some(h) = self.blend_row(ui, f, w) {
                    hits.push(h);
                }
                ui.add_space(row_gap);
            }
            ui.add_space(section);
            // 版のカード
            if heading(ui, "版", 0, "場所を足す") {
                go = Some(View::Settings);
            }
            ui.add_space(8.0);
            let list: Vec<Build> = self.builds.clone();
            if list.is_empty() {
                ui.add(egui::Label::new(RichText::new("Blender がまだ見つかっていません。右の「場所を足す」で、ビルドした Falcon Engine のフォルダを足してください。公式の Blender は ~/Applications などに置くと自動で出ます").color(FAINT)).wrap());
            }
            let gap = DASH_GAP;
            let cols = ((w + gap) / (300.0 + gap)).floor().max(1.0) as usize;
            let cw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
            for row in list.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for b in row {
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(cw, 76.0), Sense::click());
                        let p = ui.painter();
                        p.rect_filled(r, CornerRadius::same(14), if resp.hovered() { CARD_HI } else { CARD });
                        p.rect_stroke(r, CornerRadius::same(14), Stroke::new(1.0, LINE), StrokeKind::Inside);
                        paint_build_icon(ui, Rect::from_min_size(r.min + Vec2::new(14.0, 14.0), Vec2::splat(48.0)), b, 12);
                        let x = r.left() + 76.0;
                        let p = ui.painter();
                        // 起動のボタンは ▶ だけにして、名前の幅を空ける(4 枚並びで「Falcon Engin…」と切れていた)
                        let br = Rect::from_min_size(Pos2::new(r.right() - 14.0 - 40.0, r.center().y - 16.0), Vec2::new(40.0, 32.0));
                        let name_w = br.left() - 12.0 - x;
                        // 名前と状態の 2 行を、印(48)と同じ上下の真ん中に
                        p.galley(Pos2::new(x, r.top() + 17.0), elide(ui, &b.title, bold(15.0), TEXT, name_w), TEXT);
                        let (dot, state) = self.state_of(b);
                        p.circle_filled(Pos2::new(x + 3.5, r.top() + 51.0), 3.5, dot);
                        p.text(Pos2::new(x + 12.0, r.top() + 51.0), Align2::LEFT_CENTER, state, FontId::proportional(12.0), MUTED);
                        if place_fill(ui, br, true, row_button(I_PLAY.to_string())).on_hover_text("起動する").clicked() {
                            actions.push(Action::Launch(b.key.clone()));
                        }
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(&b.title).clicked() {
                            open_ver = Some(b.key.clone());
                        }
                    }
                });
                ui.add_space(row_gap);
            }
            ui.add_space(section);
            // 最近の絵
            if heading(ui, "最近の絵", 0, "すべて") {
                go = Some(View::Renders);
            }
            ui.add_space(8.0);
            let items: Vec<Media> = self.gallery.iter().flat_map(|a| a.items.iter().filter(|m| m.frames.is_empty()).take(2).cloned()).take(8).collect();
            if items.is_empty() {
                ui.label(RichText::new(if self.gallery_rx.is_some() { "絵を集めています…" } else { "絵はまだありません。" }).color(FAINT));
            }
            let cols = ((w + gap) / (240.0 + gap)).floor().max(1.0) as usize;
            let cw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
            let mut click = None;
            for (ri, row) in items.chunks(cols).enumerate() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for (ci, m) in row.iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(cw, cw * 9.0 / 16.0), Sense::click());
                        self.paint_thumb(ui, r, m, CornerRadius::same(12), true);
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            click = Some(ri * cols + ci);
                        }
                    }
                });
                ui.add_space(row_gap);
            }
            if let Some(i) = click {
                self.lightbox = Some((items.clone(), i, PathBuf::new()));
            }
        });
        self.blend_hits(hits);
        self.apply(actions);
        if let Some(k) = open_ver {
            self.open_version(&k, None);
        }
        if let Some(v) = go {
            self.goto(v);
        }
    }

    // ---------- 版の頁 ----------

    fn version_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let Some(b) = self.cur_build() else {
            ui.label(RichText::new("Blender が見つかっていません。設定で場所を足してください").color(FAINT));
            return;
        };
        if self.gallery.is_empty() && self.gallery_rx.is_none() {
            self.start_gallery(ctx);
        }
        if self.blends.is_none() {
            self.blends = Some(Arc::new(start::recent_blends()));
        }
        // 窓へ落とされた .blend は、探す欄へ入れる(「パスで開く」で開ける)
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if let Some(p) = dropped.into_iter().find(|p| p.extension().is_some_and(|e| e == "blend")) {
            self.blend_query = p.display().to_string();
            self.start_tab = StartTab::Blend;
        }
        let mut actions = vec![];
        Self::page_scroll(ui, ("ver", b.key.clone()), |ui, w| {
            self.version_header(ui, &b, &mut actions);
            ui.add_space(16.0);
            let (lr, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
            ui.painter().rect_filled(lr, CornerRadius::ZERO, LINE);
            ui.add_space(16.0);
            self.version_tabs(ui, &b);
            ui.add_space(14.0);
            match self.start_tab {
                StartTab::Blend => self.blend_page(ui, w),
                StartTab::Renders => self.renders_grid(ui, Some(&b), w),
                StartTab::Files => self.files_page(ui, &b, w),
            }
        });
        self.apply(actions);
    }

    fn version_header(&mut self, ui: &mut egui::Ui, b: &Build, actions: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            let (ir, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
            paint_build_icon(ui, ir, b, 14);
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.add_space(4.0);
                ui.label(RichText::new(&b.title).font(bold(24.0)).color(TEXT));
                ui.label(RichText::new(format!("{I_HDD}  {}", b.what)).size(13.5).color(MUTED));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let round = |icon: &str| egui::Button::new(RichText::new(icon).size(15.0).color(TEXT)).fill(CARD).stroke(Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(22)).min_size(Vec2::splat(44.0));
                if ui.add_enabled(b.dir.is_dir(), round(I_FOLDER)).on_hover_text("フォルダを開く").clicked() {
                    actions.push(Action::Folder(b.dir.clone()));
                }
                let btn = egui::Button::new(RichText::new(format!("{I_PLAY}   起動")).font(bold(16.0)).color(ON_ACCENT)).fill(ACCENT).stroke(Stroke::NONE).corner_radius(CornerRadius::same(12)).min_size(Vec2::new(118.0, 44.0));
                if ui.add(btn).clicked() {
                    actions.push(Action::Launch(b.key.clone()));
                }
            });
        });
    }

    fn version_tabs(&mut self, ui: &mut egui::Ui, b: &Build) {
        let n_blend = self.blends.as_ref().map(|v| v.len()).unwrap_or(0);
        let n_renders: usize = self.gallery.iter().filter(|a| scan::album_matches(a, b)).map(|a| a.items.len()).sum();
        let tabs = [(StartTab::Blend, I_CUBE, ".blend", n_blend), (StartTab::Renders, I_PICTURE, "ライブラリ", n_renders), (StartTab::Files, I_FOLDER, "ファイル", 0)];
        egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(14)).inner_margin(egui::Margin::same(5)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (tab, icon, text, n) in tabs {
                    let on = tab == self.start_tab;
                    let c = if on { ACCENT_TEXT } else { TEXT };
                    let mut job = egui::text::LayoutJob::default();
                    let f = |font: FontId, color: Color32| egui::TextFormat { font_id: font, color, valign: egui::Align::Center, ..Default::default() };
                    job.append(&format!("{icon}   "), 0.0, f(FontId::proportional(13.0), if on { ACCENT_TEXT } else { MUTED }));
                    job.append(text, 0.0, f(bold(13.5), c));
                    if n > 0 {
                        job.append(&format!("  {n}"), 0.0, f(FontId::proportional(12.0), if on { ACCENT_TEXT.gamma_multiply(0.8) } else { FAINT }));
                    }
                    let resp = ui.add(egui::Button::new(job).fill(if on { ACCENT.gamma_multiply(0.16) } else { Color32::TRANSPARENT }).stroke(Stroke::NONE).corner_radius(CornerRadius::same(10)).min_size(Vec2::new(0.0, 36.0)));
                    if resp.clicked() {
                        self.start_tab = tab;
                        self.album_open = None;
                    }
                }
            });
        });
    }

    // ---------- .blend ----------

    fn blend_page(&mut self, ui: &mut egui::Ui, w: f32) {
        let list = self.blends.clone().unwrap_or_default();
        let typed = PathBuf::from(self.blend_query.trim().trim_matches('\'').trim_matches('"'));
        let is_path = typed.is_file();
        let mut reload = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let n = list.len();
            search_box(ui, &mut self.blend_query, &format!("{n} 個の中から探す · .blend のパスを貼ると開けます"), (w - 270.0).max(200.0));
            if ui.add(soft_button(format!("{I_REFRESH}  読み直す"))).clicked() {
                reload = true;
            }
            if ui.add_enabled(is_path, accent_button(format!("{I_PLAY}  パスで開く"))).on_hover_text("探す欄に貼ったパスの .blend を、使う版で開きます").clicked() {
                self.open_blend(&typed);
            }
        });
        if reload {
            self.blends = Some(Arc::new(start::recent_blends()));
        }
        ui.add_space(10.0);
        // 絞り込みの札(保存した版)
        let mut vers: Vec<String> = vec![];
        for f in list.iter() {
            let v = if f.compressed { "圧縮".to_string() } else if f.version.is_empty() { "不明".into() } else { format!("Blender {}", f.version) };
            if !vers.contains(&v) {
                vers.push(v);
            }
        }
        vers.sort();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(RichText::new(I_FILTER).size(13.0).color(MUTED));
            for v in std::iter::once("すべて".to_string()).chain(vers) {
                let on = if v == "すべて" { self.blend_ver.is_none() } else { self.blend_ver.as_deref() == Some(v.as_str()) };
                let b = egui::Button::new(RichText::new(&v).size(12.5).color(if on { ACCENT_TEXT } else { MUTED })).fill(if on { ACCENT.gamma_multiply(0.14) } else { Color32::TRANSPARENT }).stroke(Stroke::new(1.0, if on { ACCENT.gamma_multiply(0.7) } else { LINE })).corner_radius(CornerRadius::same(10)).min_size(Vec2::new(0.0, 28.0));
                if ui.add(b).clicked() {
                    self.blend_ver = if v == "すべて" { None } else { Some(v) };
                }
            }
        });
        ui.add_space(10.0);
        let q = if is_path { String::new() } else { self.blend_query.trim().to_lowercase() };
        let shown: Vec<BlendFile> = list
            .iter()
            .filter(|f| q.is_empty() || f.path.display().to_string().to_lowercase().contains(&q))
            .filter(|f| {
                let v = if f.compressed { "圧縮".to_string() } else if f.version.is_empty() { "不明".into() } else { format!("Blender {}", f.version) };
                self.blend_ver.as_ref().is_none_or(|x| *x == v)
            })
            .cloned()
            .collect();
        if shown.is_empty() {
            ui.label(RichText::new(if list.is_empty() { "最近開いた .blend がありません。" } else { "当てはまる物がありません。" }).color(FAINT));
        }
        let mut hits = vec![];
        for f in &shown {
            if let Some(h) = self.blend_row(ui, f, w) {
                hits.push(h);
            }
            ui.add_space(8.0);
        }
        self.blend_hits(hits);
    }

    /// .blend の 1 行(絵・名前・場所・保存した版・開く・…)
    fn blend_row(&mut self, ui: &mut egui::Ui, f: &BlendFile, w: f32) -> Option<BlendHit> {
        let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 70.0), Sense::click());
        if !ui.is_rect_visible(r) {
            return None;
        }
        let mut hit = None;
        let p = ui.painter().clone();
        p.rect_filled(r, CornerRadius::same(14), if resp.hovered() { CARD_HI } else { CARD });
        p.rect_stroke(r, CornerRadius::same(14), Stroke::new(1.0, LINE), StrokeKind::Inside);
        let tr = Rect::from_min_size(r.min + Vec2::new(12.0, 11.0), Vec2::splat(48.0));
        match self.blend_thumb_of(&f.path) {
            Some(t) => {
                p.rect_filled(tr, CornerRadius::same(10), BG);
                egui::Image::new(format!("file://{}", t.display())).corner_radius(CornerRadius::same(10)).paint_at(ui, tr);
            }
            None => {
                p.rect_filled(tr, CornerRadius::same(10), hue_color(&f.path.display().to_string(), 0.2));
                p.text(tr.center(), Align2::CENTER_CENTER, I_CUBE, FontId::proportional(18.0), TEXT.gamma_multiply(0.5));
            }
        }
        let x = tr.right() + 14.0;
        let name = f.path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let name_w = (w * 0.42).max(160.0);
        let g = elide(ui, &name, bold(14.5), TEXT, name_w);
        let nw = g.size().x;
        p.galley(Pos2::new(x, r.top() + 14.0), g, TEXT);
        let dir = f.path.parent().and_then(|d| d.file_name()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        p.galley(Pos2::new(x + nw + 10.0, r.top() + 16.0), elide(ui, &format!("{I_FOLDER}  {dir}"), FontId::proportional(12.5), MUTED, (w * 0.5 - nw).max(40.0)), MUTED);
        p.text(Pos2::new(x, r.top() + 50.0), Align2::LEFT_CENTER, format!("{}  ·  {:.0} MB", ago(f.ts), f.bytes as f64 / 1e6), FontId::proportional(12.0), FAINT);
        // 真ん中: 保存した版
        let ver = if f.compressed { "圧縮して保存".to_string() } else if f.version.is_empty() { "版は不明".into() } else { format!("Blender {} で保存", f.version) };
        p.text(Pos2::new(r.left() + w * 0.62, r.center().y), Align2::CENTER_CENTER, format!("{I_CUBE}  {ver}"), FontId::proportional(13.0), MUTED);
        // 右: 開く・…
        let mr = Rect::from_min_size(Pos2::new(r.right() - 44.0, r.center().y - 16.0), Vec2::new(32.0, 32.0));
        let br = Rect::from_min_size(Pos2::new(mr.left() - 92.0, r.center().y - 16.0), Vec2::new(86.0, 32.0));
        if place_fill(ui, br, true, row_button(format!("{I_PLAY}  開く"))).on_hover_text("使う版で開く").clicked() {
            hit = Some(BlendHit::Open(f.path.clone()));
        }
        let more = place_fill(ui, mr, true, egui::Button::new(RichText::new(I_MORE).size(14.0).color(MUTED)).frame(false));
        egui::Popup::menu(&more).show(|ui| {
            ui.set_min_width(220.0);
            if ui.button(format!("{I_PLAY}   使う版で開く")).clicked() {
                hit = Some(BlendHit::Open(f.path.clone()));
            }
            if ui.button(format!("{I_TASKS}   レンダリングの一覧に足す")).clicked() {
                hit = Some(BlendHit::Queue(f.path.clone()));
            }
            if ui.button(format!("{I_FOLDER}   フォルダを開く")).clicked() {
                hit = Some(BlendHit::Folder(f.path.clone()));
            }
        });
        if hit.is_none() && resp.on_hover_text(f.path.display().to_string()).double_clicked() {
            hit = Some(BlendHit::Open(f.path.clone()));
        }
        hit
    }

    fn blend_hits(&mut self, hits: Vec<BlendHit>) {
        for h in hits {
            match h {
                BlendHit::Open(p) => self.open_blend(&p),
                BlendHit::Queue(p) => {
                    if let Some(b) = self.cur_build() {
                        self.queue.add(p.clone(), &b, None);
                        self.message = format!("{} をレンダリングの一覧に足しました({})", p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), b.title);
                    }
                }
                BlendHit::Folder(p) => {
                    if let Some(d) = p.parent() {
                        let _ = Command::new("xdg-open").arg(d).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
                    }
                }
            }
        }
    }

    // ---------- ライブラリ(レンダリング結果) ----------

    /// シーンの名前の手がかり(見出し, 探す語)。長い語を先に
    fn scene_words(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = vec![];
        let mut push = |title: String, word: &str| {
            let w = norm(word);
            if !w.is_empty() && !out.iter().any(|x| x.1 == w) {
                out.push((title, w));
            }
        };
        // 手で書いた物(~/.config/falcon-launcher/シーンの名前.txt。1 行に「見出し<TAB>語,語」)
        for line in std::fs::read_to_string(config_dir().join("シーンの名前.txt")).unwrap_or_default().lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (title, words) = line.split_once('\t').unwrap_or((line, line));
            for w in words.split(',') {
                push(title.trim().to_string(), w.trim());
            }
        }
        // 最近開いた .blend と、レンダリングの一覧の .blend
        let paths = self.blends.iter().flat_map(|v| v.iter().map(|b| b.path.clone())).chain(self.queue.snapshot().into_iter().map(|j| j.source));
        for p in paths {
            if let Some(w) = p.file_stem().and_then(|s| scene_word(&s.to_string_lossy())) {
                push(scene_title(&w), &w);
            }
        }
        for w in ["bistro", "junkshop", "classroom", "barbershop", "pavillon", "sponza", "lone monk", "monster", "wanderer", "cornell"] {
            push(scene_title(w), w);
        }
        out.sort_by_key(|x| std::cmp::Reverse(x.1.chars().count()));
        out
    }

    /// 絵のシーン。予約の出力はフォルダの名前の .blend から、ほかは絵のファイル名、無ければ組の名前から
    /// (1 つの組に色々なシーンが入っていることがあるので、絵ごとに見る)
    fn scene_of(a: &Album, m: &Media, words: &[(String, String)]) -> String {
        if a.dir.starts_with(scan::render_dir()) {
            let n = a.dir.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let blend = n.split_once(' ').map(|x| x.1).unwrap_or(&n);
            let blend = blend.rsplit_once(" [").map(|x| x.0).unwrap_or(blend);
            if let Some(w) = scene_word(blend) {
                return words.iter().find(|x| x.1 == w).map(|x| x.0.clone()).unwrap_or_else(|| scene_title(&w));
            }
        }
        let file = m.frames.first().unwrap_or(&m.path).file_stem().map(|s| norm(&s.to_string_lossy())).unwrap_or_default();
        let title = norm(&a.title);
        [file, title].iter().find_map(|t| words.iter().find(|x| t.contains(x.1.as_str()))).map(|x| x.0.clone()).unwrap_or_else(|| NO_SCENE.into())
    }

    fn renders_grid(&mut self, ui: &mut egui::Ui, only: Option<&Build>, w: f32) {
        let gallery = self.gallery.clone();
        let look_before = self.look.clone();
        self.sweep_gallery_tex(ui.ctx());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            search_box(ui, &mut self.gallery_query, "組の名前・説明で探す", w);
        });
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let sort = ui.add(soft_button(format!("{I_SORT}  {}  {I_DOWN}", if self.render_old_first { "古い順" } else { "新しい順" })));
            egui::Popup::menu(&sort).show(|ui| {
                if ui.selectable_label(!self.render_old_first, "新しい順").clicked() {
                    self.render_old_first = false;
                }
                if ui.selectable_label(self.render_old_first, "古い順").clicked() {
                    self.render_old_first = true;
                }
            });
            let gname = |g: Group| match g {
                Group::Period => "期間ごと",
                Group::Album => "組ごと",
                Group::Scene => "シーンごと",
            };
            let group = ui.add(soft_button(format!("{I_GRID}  {}  {I_DOWN}", gname(self.look.group))));
            egui::Popup::menu(&group).show(|ui| {
                for g in [Group::Period, Group::Album, Group::Scene] {
                    if ui.selectable_label(self.look.group == g, gname(g)).clicked() {
                        self.look.group = g;
                    }
                }
            });
            // 期間の幅(1 週間〜1 年)
            if self.look.group == Group::Period {
                ui.add_space(6.0);
                ui.label(RichText::new("幅").size(13.0).color(MUTED));
                ui.add(egui::Slider::new(&mut self.look.period, 0..=5).show_value(false)).on_hover_text("左ほど細かく(1 週間)、右ほど大きく(1 年)まとめます");
                ui.label(RichText::new(PERIODS[self.look.period.min(5) as usize]).font(bold(13.0)).color(TEXT));
            }
            // 横の枚数(0 は幅に合わせる)
            ui.add_space(6.0);
            ui.label(RichText::new("横の枚数").size(13.0).color(MUTED));
            ui.add(egui::Slider::new(&mut self.look.cols, 0..=10).show_value(false)).on_hover_text("いちばん左は、頁の幅に合わせて決めます");
            ui.label(RichText::new(if self.look.cols == 0 { "自動".to_string() } else { format!("{} 枚", self.look.cols) }).font(bold(13.0)).color(TEXT));
        });
        if self.look != look_before {
            self.look.save();
        }
        ui.add_space(14.0);
        if gallery.is_empty() {
            ui.label(RichText::new(if self.gallery_rx.is_some() { "絵と動画を集めています…" } else { "絵も動画もまだありません。" }).color(FAINT));
            return;
        }
        let q = self.gallery_query.to_lowercase();
        let mut albums: Vec<&Album> = gallery.iter().filter(|a| only.is_none_or(|b| scan::album_matches(a, b))).filter(|a| q.is_empty() || a.title.to_lowercase().contains(&q) || a.note.to_lowercase().contains(&q)).collect();
        albums.sort_by_key(|a| a.ts);
        if !self.render_old_first {
            albums.reverse();
        }
        // 組を見出しにまとめる(並びは保つ)
        let mut groups: Vec<(String, String, Vec<(String, Media)>)> = vec![];
        let words = if self.look.group == Group::Scene { self.scene_words() } else { vec![] };
        for a in albums {
            if self.look.group == Group::Scene {
                for m in &a.items {
                    let s = Self::scene_of(a, m, &words);
                    let key = format!("scene:{s}");
                    match groups.iter_mut().find(|g| g.0 == key) {
                        Some(g) => g.2.push((a.title.clone(), m.clone())),
                        None => groups.push((key, s, vec![(a.title.clone(), m.clone())])),
                    }
                }
                continue;
            }
            let (key, label) = match self.look.group {
                Group::Album | Group::Scene => (a.dir.display().to_string(), a.title.clone()),
                Group::Period => {
                    let (k, l) = period_label(a.ts, self.look.period);
                    (format!("p{}:{k}", self.look.period), l)
                }
            };
            let items = a.items.iter().map(|m| (a.title.clone(), m.clone()));
            match groups.iter_mut().find(|g| g.0 == key) {
                Some(g) => g.2.extend(items),
                None => groups.push((key, label, items.collect())),
            }
        }
        // シーンの分からない組は最後に
        if let Some(i) = groups.iter().position(|g| g.1 == NO_SCENE) {
            let g = groups.remove(i);
            groups.push(g);
        }
        if groups.is_empty() {
            ui.label(RichText::new("当てはまる物がありません。").color(FAINT));
            return;
        }
        let gap = 12.0;
        let cols = if self.look.cols > 0 { self.look.cols as usize } else { ((w + gap) / (280.0 + gap)).floor().max(1.0) as usize };
        let cw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
        let th = cw * 9.0 / 16.0;
        let mut click = None;
        // 先読みは画面 1 枚分先まで、控えに残すのは 3 枚分まで
        let clip = ui.clip_rect();
        let near = clip.expand2(Vec2::new(0.0, clip.height() * PREFETCH_SCREENS));
        let keep = clip.expand2(Vec2::new(0.0, clip.height() * KEEP_SCREENS));
        let frame = ui.ctx().cumulative_frame_nr();
        for (key, label, items) in &groups {
            let closed = self.render_closed.contains(key);
            let (hr, hresp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click());
            let p = ui.painter();
            p.text(Pos2::new(hr.left() + 8.0, hr.center().y), Align2::CENTER_CENTER, if closed { I_DOWN } else { I_UP }, FontId::proportional(11.0), MUTED);
            let g = elide(ui, label, bold(15.0), TEXT, w - 120.0);
            let lw = g.size().x;
            p.galley(Pos2::new(hr.left() + 24.0, hr.center().y - g.size().y / 2.0), g, TEXT);
            let cnt = items.len().to_string();
            let cr = Rect::from_min_size(Pos2::new(hr.left() + 32.0 + lw, hr.center().y - 10.0), Vec2::new(10.0 + 7.0 * cnt.len() as f32, 20.0));
            p.rect_filled(cr, CornerRadius::same(10), CARD_HI);
            p.text(cr.center(), Align2::CENTER_CENTER, cnt, FontId::proportional(11.5), MUTED);
            if hresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !self.render_closed.remove(key) {
                self.render_closed.insert(key.clone());
            }
            let (lr, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
            ui.painter().rect_filled(lr, CornerRadius::ZERO, LINE);
            ui.add_space(12.0);
            if !closed {
                for (ri, row) in items.chunks(cols).enumerate() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for (ci, (title, m)) in row.iter().enumerate() {
                            let (r, resp) = ui.allocate_exact_size(Vec2::new(cw, th), Sense::click());
                            if ui.is_rect_visible(r) {
                                self.paint_thumb(ui, r, m, CornerRadius::same(12), true);
                                if resp.hovered() {
                                    ui.painter().rect_stroke(r, CornerRadius::same(12), Stroke::new(2.0, ACCENT.gamma_multiply(0.8)), StrokeKind::Inside);
                                }
                            } else if near.intersects(r) {
                                self.prefetch_thumb(ui.ctx(), m, r.size());
                            }
                            if keep.intersects(r) {
                                if let Some(uri) = self.thumb_uri(m, false) {
                                    self.gallery_tex.insert(uri, frame);
                                }
                            }
                            let tip = if m.caption.is_empty() { title.clone() } else { format!("{title}\n{}", m.caption) };
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked() {
                                click = Some((items.iter().map(|x| x.1.clone()).collect::<Vec<_>>(), ri * cols + ci));
                            }
                        }
                    });
                    ui.add_space(gap);
                }
            }
            ui.add_space(10.0);
        }
        if let Some((list, i)) = click {
            self.lightbox = Some((list, i, PathBuf::new()));
        }
    }

    // ---------- 設定 ----------

    fn settings_card(ui: &mut egui::Ui, w: f32, title: &str, note: &str, add: impl FnOnce(&mut egui::Ui, f32)) {
        egui::Frame::new().fill(CARD.gamma_multiply(0.6)).stroke(Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(14)).inner_margin(egui::Margin::same(18)).show(ui, |ui| {
            let iw = w - 36.0;
            ui.set_width(iw);
            ui.label(RichText::new(title).font(bold(16.0)).color(TEXT));
            if !note.is_empty() {
                ui.label(RichText::new(note).size(12.0).color(FAINT));
            }
            ui.add_space(10.0);
            add(ui, iw);
        });
        ui.add_space(14.0);
    }

    /// 名前・値の 1 行(左に名前、右に値)
    fn setting_row(ui: &mut egui::Ui, w: f32, name: &str, tip: &str, add: impl FnOnce(&mut egui::Ui)) {
        ui.horizontal(|ui| {
            ui.set_min_height(34.0);
            // 名前は左寄せ
            ui.allocate_ui_with_layout(Vec2::new(220.0, 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_width(220.0);
                let r = ui.label(RichText::new(name).size(13.5).color(MUTED));
                if !tip.is_empty() {
                    r.on_hover_text(tip);
                }
            });
            ui.allocate_ui_with_layout(Vec2::new(w - 230.0, 30.0), egui::Layout::left_to_right(egui::Align::Center), add);
        });
    }

    fn settings_page(&mut self, ui: &mut egui::Ui, w: f32, ctx: &egui::Context) {
        ui.label(RichText::new("設定").font(bold(24.0)).color(TEXT));
        ui.add_space(14.0);
        // 起動できる Blender: 自分でビルドした Falcon Engine は場所を足し、公式は自動で探す
        let (mut rescan, mut add, mut remove) = (false, false, None);
        let search = crate::places::places().blender_search.iter().map(|s| format!("{s}・")).collect::<String>();
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if let Some(p) = dropped.first() {
            self.place_input = p.display().to_string();
        }
        Self::settings_card(ui, w, "Falcon Engine と Blender の場所", "ビルドした Falcon Engine は、ビルド先(bin/blender があるフォルダ)を足します。ランチャーはビルドをしません", |ui, iw| {
            ui.horizontal(|ui| {
                let e = ui.add(egui::TextEdit::singleline(&mut self.place_input).hint_text("フォルダのパスを貼る・落とす(例: ~/falcon-build)").desired_width((iw - 340.0).max(200.0)).margin(egui::Margin::symmetric(10, 8)));
                let enter = e.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.add_enabled(!self.place_input.trim().is_empty(), soft_button("場所を足す")).clicked() || enter {
                    add = true;
                }
                if ui.add(soft_button(format!("{I_EXT}  ビルドの手順"))).on_hover_text(BUILD_DOC).clicked() {
                    open_url(BUILD_DOC);
                }
            });
            ui.add_space(8.0);
            let added = scan::added();
            for b in self.builds.iter().filter(|b| !b.official) {
                Self::setting_row(ui, iw, &b.title, "", |ui| {
                    if added.contains(&b.dir) && ui.add(soft_button("外す")).on_hover_text("一覧から外します(ファイルは消しません)").clicked() {
                        remove = Some(b.dir.clone());
                    }
                    Self::path_cell(ui, &b.dir);
                });
            }
            // 足したのに、本体が無くなっている場所
            for d in added.iter().filter(|d| !self.builds.iter().any(|b| b.dir == **d)) {
                Self::setting_row(ui, iw, "使えない場所", "blender が無いか、ほかの場所と同じ本体です", |ui| {
                    if ui.add(soft_button("外す")).clicked() {
                        remove = Some(d.clone());
                    }
                    Self::path_cell(ui, d);
                });
            }
            ui.add_space(8.0);
            ui.add(egui::Label::new(RichText::new(format!("公式の Blender は {search}~/Applications・~/Downloads・~/.local/opt・/opt の blender-* と、/usr/bin・snap・Steam・flatpak から自動で探します")).size(12.5).color(MUTED)).wrap());
            let list: Vec<&Build> = self.builds.iter().filter(|b| b.official).collect();
            if list.is_empty() {
                ui.label(RichText::new("公式の Blender は見つかっていません").size(12.5).color(FAINT));
            }
            for b in list {
                Self::setting_row(ui, iw, &b.title, "", |ui| Self::path_cell(ui, &b.bin));
            }
            ui.add_space(4.0);
            if ui.add(soft_button(format!("{I_REFRESH}  探し直す"))).clicked() {
                rescan = true;
            }
        });
        if add {
            self.message = match scan::add_place(&self.place_input) {
                Ok(d) => {
                    self.place_input.clear();
                    format!("{} を足しました", d.display())
                }
                Err(e) => e,
            };
            self.rescan();
        }
        if let Some(d) = remove {
            self.message = match scan::remove_place(&d) {
                Ok(()) => format!("{} を一覧から外しました", d.display()),
                Err(e) => e,
            };
            self.rescan();
        }
        if rescan {
            self.refresh_all(ctx);
        }
        // レンダリングの一覧のデフォルト
        let mut s = self.queue.settings();
        let before = s.clone();
        Self::settings_card(ui, w, "レンダリングの一覧", "描く時の重さの決まり。一覧の頁の調整と同じ値です(次の 1 本から効きます)", |ui, iw| {
            let ncpu = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as u32;
            Self::setting_row(ui, iw, "CPU のスレッド", "0 は全部", |ui| {
                ui.add(egui::DragValue::new(&mut s.threads).range(0..=ncpu).custom_formatter(|v, _| if v == 0.0 { "全部".into() } else { format!("{v:.0} 本") }));
                ui.label(RichText::new(format!("この PC は {ncpu} 本")).size(12.0).color(FAINT));
            });
            Self::setting_row(ui, iw, "優先度(nice)", "0〜19。大きいほど後回しにして、ほかの作業を重くしない", |ui| {
                ui.add(egui::DragValue::new(&mut s.nice).range(0..=19).custom_formatter(|v, _| format!("nice {v:.0}")));
            });
            Self::setting_row(ui, iw, "RAM の上限", "超えると描いている物だけが止められる(systemd のスコープ)", |ui| {
                ui.add(egui::DragValue::new(&mut s.ram_gb).range(0.0..=1024.0).speed(0.5).custom_formatter(|v, _| if v == 0.0 { "上限なし".into() } else { format!("{v:.0} GB") }));
            });
            Self::setting_row(ui, iw, "VRAM の上限", "全体の VRAM がこれに近い時は次を始めず、超えたら止める", |ui| {
                ui.add(egui::DragValue::new(&mut s.vram_mib).range(0..=81920).speed(64.0).custom_formatter(|v, _| if v == 0.0 { "上限なし".into() } else { format!("{v:.0} MiB") }));
            });
        });
        if s.threads != before.threads || s.nice != before.nice || s.ram_gb != before.ram_gb || s.vram_mib != before.vram_mib {
            if s.nice != before.nice && self.queue.is_running() {
                if let Err(e) = self.queue.renice(s.nice) {
                    self.message = e;
                }
            }
            self.queue.set_settings(s);
        }
        // Blender との連携
        let mut install = false;
        Self::settings_card(ui, w, "Blender との連携", "シーンの「ランチャーに登録」を使うためのアドオン(Falcon Launcher Link)", |ui, iw| {
            Self::setting_row(ui, iw, "アドオン", "ランチャーに入っています(falcon_launcher_link.py)", |ui| {
                if ui.add(soft_button(format!("{I_EXT}  アドオンを入れる"))).on_hover_text("~/.config/blender/<版>/scripts/addons へ写します").clicked() {
                    install = true;
                }
                ui.label(RichText::new("入れたあと、Blender の設定 > アドオンで有効にします").size(12.0).color(FAINT));
            });
            Self::setting_row(ui, iw, "届け先", "アドオンがシーンの写しを置く所(~/.config/falcon-launcher/連携.tsv)", |ui| {
                Self::path_cell(ui, &queue::inbox_dir());
            });
        });
        if install {
            let v = queue::install_addon();
            self.message = if v.is_empty() { "アドオンを写せませんでした".into() } else { format!("アドオンを Blender {} へ写しました。設定 > アドオンで「Falcon Launcher Link」を有効にしてください", v.join(" · ")) };
        }
        // 置き場所
        Self::settings_card(ui, w, "置き場所", "押すとファイルの画面で開きます", |ui, iw| {
            let pl = crate::places::places();
            let places: [(&str, PathBuf); 5] = [
                ("レンダリングの出力", PathBuf::from(&pl.render)),
                ("ギャラリー(手で置く絵)", PathBuf::from(&pl.gallery)),
                ("連番を動画にした物", PathBuf::from(&pl.seq)),
                ("ランチャーの設定(場所.tsv で置き場を変えられます)", config_dir()),
                ("小さな絵の控え", PathBuf::from(format!("{}/.cache/falcon-launcher", std::env::var("HOME").unwrap_or_default()))),
            ];
            for (name, path) in places {
                Self::setting_row(ui, iw, name, "", |ui| Self::path_cell(ui, &path));
            }
        });
        // ランチャーについて
        Self::settings_card(ui, w, "ランチャーについて", "", |ui, iw| {
            Self::setting_row(ui, iw, "版", "", |ui| {
                ui.label(RichText::new(format!("Falcon Launcher {} · Linux", env!("CARGO_PKG_VERSION"))).size(13.5).color(TEXT));
            });
        });
    }

    /// パスと「開く」
    fn path_cell(ui: &mut egui::Ui, path: &Path) {
        let exists = path.exists();
        let r = ui.add(egui::Button::new(RichText::new(format!("{I_FOLDER}  開く")).size(12.5).color(if exists { TEXT } else { FAINT })).fill(CARD).stroke(Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(8)).min_size(Vec2::new(0.0, 28.0)));
        if exists && r.clicked() {
            let target = if path.is_file() { path.parent().unwrap_or(path) } else { path };
            let _ = Command::new("xdg-open").arg(target).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        }
        ui.add(egui::Label::new(RichText::new(path.display().to_string()).family(egui::FontFamily::Monospace).size(12.0).color(if exists { MUTED } else { FAINT })).truncate());
        if !exists {
            ui.label(RichText::new("まだ無い").size(11.5).color(FAINT));
        }
    }

    // ---------- ホームの起動の塊 ----------

    fn launch_block(&mut self, ui: &mut egui::Ui, b: &Build, actions: &mut Vec<Action>) {
        // 印と大きな名前
        ui.horizontal(|ui| {
            let (ir, _) = ui.allocate_exact_size(Vec2::splat(60.0), Sense::hover());
            paint_build_icon(ui, ir, b, 14);
            ui.add_space(10.0);
            ui.label(RichText::new(&b.title).font(bold(46.0)).color(TEXT));
        });
        ui.add_space(8.0);
        let (_, state) = self.state_of(b);
        ui.label(RichText::new(format!("{}  ·  {state}", b.what)).size(14.5).color(MUTED));
        ui.add_space(18.0);
        // 起動(⋯)・版・フォルダ
        let h = 56.0;
        let row = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = DASH_GAP;
            egui::Frame::new().fill(ACCENT).corner_radius(CornerRadius::same(12)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.horizontal(|ui| {
                    let main = ui.add(egui::Button::new(RichText::new(format!("{I_PLAY}   起動")).font(bold(17.0)).color(ON_ACCENT)).fill(Color32::TRANSPARENT).stroke(Stroke::NONE).min_size(Vec2::new(150.0, h)));
                    if main.on_hover_text("ファイルを開かずに、新しく起動します").clicked() {
                        actions.push(Action::Launch(b.key.clone()));
                    }
                });
            });
            // 版(押すと選べる)
            let (r, resp) = ui.allocate_exact_size(Vec2::new(300.0, h), Sense::click());
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            let p = ui.painter();
            p.rect_filled(r, CornerRadius::same(12), if resp.hovered() { CARD_HI } else { CARD });
            p.rect_stroke(r, CornerRadius::same(12), Stroke::new(1.0, LINE), StrokeKind::Inside);
            p.text(Pos2::new(r.left() + 16.0, r.top() + 15.0), Align2::LEFT_CENTER, "版", FontId::proportional(11.0), FAINT);
            p.galley(Pos2::new(r.left() + 16.0, r.top() + 24.0), elide(ui, &b.title, bold(14.5), TEXT, r.width() - 52.0), TEXT);
            p.text(Pos2::new(r.right() - 18.0, r.center().y), Align2::CENTER_CENTER, I_DOWN, FontId::proportional(11.0), MUTED);
            let groups = self.start_groups();
            egui::Popup::menu(&resp).show(|ui| {
                ui.set_min_width(300.0);
                egui::ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
                    for (head, list) in &groups {
                        ui.label(RichText::new(*head).size(11.0).color(FAINT));
                        for x in list {
                            if ui.selectable_label(x.key == b.key, &x.title).clicked() {
                                self.sel = x.key.clone();
                                ui.close();
                            }
                        }
                        ui.add_space(4.0);
                    }
                });
            });
            let fb = egui::Button::new(RichText::new(I_FOLDER).size(16.0).color(TEXT)).fill(CARD).stroke(Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(12)).min_size(Vec2::splat(h));
            if ui.add_enabled(b.dir.is_dir(), fb).on_hover_text("フォルダを開く").clicked() {
                actions.push(Action::Folder(b.dir.clone()));
            }
        });
        let row_w = row.response.rect.width();
        ui.add_space(DASH_GAP - ui.spacing().item_spacing.y);
        // .blend のパスを貼って開く
        let typed = PathBuf::from(self.path_paste.trim().trim_matches('\'').trim_matches('"'));
        let mut go = false;
        // 上の列(起動・版・フォルダ)の右端までの幅。高さ 48 で、中身は上下の真ん中
        let (br, _) = ui.allocate_exact_size(Vec2::new(row_w, 48.0), Sense::hover());
        ui.painter().rect_filled(br, CornerRadius::same(12), CARD);
        ui.painter().rect_stroke(br, CornerRadius::same(12), Stroke::new(1.0, LINE), StrokeKind::Inside);
        let inner = Rect::from_min_max(br.min + Vec2::new(14.0, 0.0), br.max - Vec2::new(8.0, 0.0));
        let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)));
        cui.label(RichText::new(I_CUBE).size(14.0).color(FAINT));
        let ob_w = 56.0;
        let edit_w = (inner.width() - 14.0 - ob_w - cui.spacing().item_spacing.x * 3.0).max(80.0);
        let edit = cui.add(egui::TextEdit::singleline(&mut self.path_paste).hint_text(".blend のパスを貼る・落とす").frame(egui::Frame::NONE).desired_width(edit_w).min_size(Vec2::new(0.0, 32.0)).align(Align2::LEFT_CENTER));
        if edit.lost_focus() && cui.input(|i| i.key_pressed(egui::Key::Enter)) {
            go = true;
        }
        let ob = egui::Button::new(RichText::new("開く").size(13.0).color(TEXT)).fill(CARD_HI).corner_radius(CornerRadius::same(8)).min_size(Vec2::new(ob_w, 32.0));
        if cui.add_enabled(typed.is_file(), ob).on_hover_text("使う版で開きます").clicked() {
            go = true;
        }
        if go {
            if typed.is_file() {
                self.open_blend(&typed);
                self.path_paste.clear();
            } else if !self.path_paste.trim().is_empty() {
                self.message = format!("{} がありません", typed.display());
            }
        }
    }
}
