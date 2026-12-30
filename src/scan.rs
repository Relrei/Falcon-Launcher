//! 手元の Blender(Falcon Engine・公式)と、描いた絵を探す(読むだけ。起動は main.rs から子のプロセスで)。
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::places::places;

/// 起動できる Blender 1 つ
#[derive(Clone, Debug)]
pub struct Build {
    /// 予約の一覧にも残る名前。v5 = 場所.tsv の falcon_build・add:… = 設定で足した物・prev:… = 前の版・official:… = 公式
    pub key: String,
    pub title: String,
    pub what: String,
    /// 本体のあるフォルダ(ビルド先か、展開したフォルダ)と、起動するファイル
    pub dir: PathBuf,
    pub bin: PathBuf,
    /// 起動の時に渡す環境(DLSS のランタイムの場所)
    pub env: Vec<(String, String)>,
    /// Falcon Engine の版(0.7.4)。公式の Blender や、版の分からない物は None
    pub falcon: Option<String>,
    pub official: bool,
}

/// 設定で足した場所の控え(1 行に 1 つのフォルダ)
fn added_file() -> PathBuf {
    crate::places::config_dir().join("足した Blender.txt")
}

pub fn added() -> Vec<PathBuf> {
    fs::read_to_string(added_file()).unwrap_or_default().lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(PathBuf::from).collect()
}

fn save_added(list: &[PathBuf]) -> std::io::Result<()> {
    fs::create_dir_all(crate::places::config_dir())?;
    let text: String = list.iter().map(|p| format!("{}\n", p.display())).collect();
    fs::write(added_file(), format!("# 設定で足した Falcon Engine・Blender のフォルダ(ランチャーが書く)\n{text}"))
}

/// 場所を足す。フォルダ(bin/blender か blender がある所)と、blender のファイルそのもののどちらでもよい
pub fn add_place(input: &str) -> Result<PathBuf, String> {
    let t = input.trim().trim_matches('\'').trim_matches('"');
    let p = match t.strip_prefix("~/") {
        Some(rest) => PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(rest),
        None => PathBuf::from(t),
    };
    if !p.is_absolute() {
        return Err("/ か ~/ で始まる場所を書いてください".into());
    }
    let mut dir = if p.is_file() && p.file_name().is_some_and(|n| n == "blender") { p.parent().map(Path::to_path_buf).unwrap_or_default() } else { p.clone() };
    // <ビルド先>/bin を渡された時は、ビルド先にそろえる
    if dir.file_name().is_some_and(|n| n == "bin") && dir.join("blender").is_file() && dir != Path::new("/usr/bin") {
        dir.pop();
    }
    if bin_in(&dir).is_none() {
        return Err(format!("{} に blender がありません(bin/blender か blender があるフォルダを選んでください)", p.display()));
    }
    let mut list = added();
    if list.contains(&dir) {
        return Err(format!("{} はもう足してあります", dir.display()));
    }
    list.push(dir.clone());
    save_added(&list).map_err(|e| format!("控えを書けませんでした: {e}"))?;
    Ok(dir)
}

/// 足した場所を一覧から外す(本体のファイルは消さない)
pub fn remove_place(dir: &Path) -> Result<(), String> {
    let mut list = added();
    list.retain(|p| p != dir);
    save_added(&list).map_err(|e| format!("控えを書けませんでした: {e}"))
}

fn bin_in(dir: &Path) -> Option<PathBuf> {
    [dir.join("bin/blender"), dir.join("blender")].into_iter().find(|p| p.is_file())
}

/// パスを key に使える形にする
fn path_key(p: &Path) -> String {
    p.display().to_string().trim_start_matches('/').replace('/', "-")
}

/// 足した場所の key(フォルダの名前 + パス全体の印)。描いた絵のフォルダの名前にも入るので、長くしない
fn added_key(dir: &Path) -> String {
    let h = dir.display().to_string().bytes().fold(2166136261u32, |a, b| (a ^ b as u32).wrapping_mul(16777619));
    let name: String = name_of(dir).chars().take(24).collect();
    format!("add:{name}-{h:08x}")
}

/// 一覧を作る(軽い: フォルダを見るだけ)。Falcon Engine・前の版・公式の順。同じ本体は 1 つだけ
pub fn builds() -> Vec<Build> {
    let pl = places();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut out = vec![];
    let mut push = |key: String, dir: PathBuf, prev: bool| {
        let Some(bin) = bin_in(&dir) else { return };
        if !seen.insert(fs::canonicalize(&bin).unwrap_or_else(|_| bin.clone())) {
            return;
        }
        let falcon = falcon_version(&dir);
        // 場所.tsv の falcon_build は、版が読めなくても Falcon Engine と見る
        let is_falcon = falcon.is_some() || key == "v5" || prev;
        let mut title = match (&falcon, is_falcon) {
            (Some(v), _) => format!("Falcon Engine {v}"),
            (None, true) => "Falcon Engine".into(),
            (None, false) => format!("Blender {}", blender_version(&bin)),
        };
        if prev {
            title.push_str("(前の版)");
        }
        let env = if is_falcon && !pl.dlss_runtime.is_empty() { vec![("FALCON_DLSS_RUNTIME_PATH".to_string(), pl.dlss_runtime.clone())] } else { vec![] };
        out.push(Build { key, title, what: dir.display().to_string(), dir, bin, env, falcon, official: false });
    };
    let main = PathBuf::from(&pl.falcon_build);
    push("v5".into(), main.clone(), false);
    for d in added() {
        push(added_key(&d), d, false);
    }
    // 0.2.0 までのランチャーが、更新の時に残した前の版(<ビルドした場所>/前の版/<版>/blender)
    if let Some(place) = main.parent() {
        let mut prev = sub_dirs(&place.join("前の版").to_string_lossy());
        prev.reverse();
        for d in prev {
            push(format!("prev:{}", name_of(&d)), d, true);
        }
    }
    for (bin, ver) in official_blenders() {
        if !seen.insert(fs::canonicalize(&bin).unwrap_or_else(|_| bin.clone())) {
            continue;
        }
        let dir = bin.parent().map(Path::to_path_buf).unwrap_or_default();
        out.push(Build { key: format!("official:{}", path_key(&bin)), title: format!("Blender {ver}"), what: bin.display().to_string(), dir, bin, env: vec![], falcon: None, official: true });
    }
    out
}

/// Falcon Engine の版(同梱のアドオンの bl_info の "version": (0, 7, 4) → 0.7.4)
fn falcon_version(dir: &Path) -> Option<String> {
    let addon = [dir.join("bin"), dir.to_path_buf()].iter().flat_map(|d| fs::read_dir(d).into_iter().flatten().flatten()).map(|e| e.path().join("scripts/addons_core/neural_render/__init__.py")).find(|p| p.is_file())?;
    let text = fs::read_to_string(addon).ok()?;
    let line = text.lines().find(|l| l.trim_start().starts_with("\"version\""))?;
    let inner = line.split_once('(')?.1.split_once(')')?.0;
    Some(inner.split(',').map(str::trim).filter(|x| !x.is_empty()).collect::<Vec<_>>().join("."))
}

/// その Blender で描いた組か(予約で描いた物はフォルダの名前の [key]、手で置いた物はフォルダの名前)
pub fn album_matches(a: &Album, b: &Build) -> bool {
    if a.dir.starts_with(render_dir()) {
        return a.title.ends_with(&format!("[{}]", safe_key(&b.key)));
    }
    a.curated.as_ref().is_some_and(|c| c == &b.key || c == "全体")
}

/// 手元の公式 Blender を探す(見つかれば自動で登録)。
/// 展開した blender-<版>-linux-* のフォルダと、パッケージ・flatpak・Steam・snap の本体。Falcon でビルドした物は除く
pub fn official_blenders() -> Vec<(PathBuf, String)> {
    let home = std::env::var("HOME").unwrap_or_default();
    let mut bins: Vec<PathBuf> = vec![];
    for root in places().blender_search.iter().cloned().chain([format!("{home}/Applications"), format!("{home}/Downloads"), format!("{home}/.local/opt"), "/opt".to_string()]) {
        for e in fs::read_dir(&root).into_iter().flatten().flatten() {
            let d = e.path();
            if d.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with("blender")) && d.join("blender").is_file() {
                bins.push(d.join("blender"));
            }
        }
    }
    for p in ["/usr/bin/blender".to_string(), "/usr/local/bin/blender".into(), "/snap/bin/blender".into(), format!("{home}/.local/share/Steam/steamapps/common/Blender/blender"), "/var/lib/flatpak/exports/bin/org.blender.Blender".into(), format!("{home}/.local/share/flatpak/exports/bin/org.blender.Blender")] {
        bins.push(PathBuf::from(p));
    }
    let mut seen = HashSet::new();
    let mut out = vec![];
    for b in bins {
        let Ok(real) = fs::canonicalize(&b) else { continue };
        // Falcon の本体は、フォルダの名前か、同梱のアドオンで見分ける(途中のフォルダの名前では除かない)
        let dir = real.parent().map(Path::to_path_buf).unwrap_or_default();
        if name_of(&dir).to_lowercase().contains("falcon") || falcon_version(&dir).is_some() || !seen.insert(real.clone()) {
            continue;
        }
        let ver = blender_version(&b);
        out.push((b, ver));
    }
    out.sort_by(|a, b| b.1.cmp(&a.1));
    out
}

/// 「4.5.9」など。フォルダの名前から取れなければ --version を 1 度だけ聞いて覚えておく
fn blender_version(bin: &Path) -> String {
    let dir = bin.parent().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if let Some(v) = dir.strip_prefix("blender-").map(|v| v.split("-linux").next().unwrap_or(v).to_string()) {
        return v;
    }
    let cache = PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".config/falcon-launcher/公式の版.tsv");
    let mt = fs::metadata(bin).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    let text = fs::read_to_string(&cache).unwrap_or_default();
    let tag = format!("{}\t{mt}\t", bin.display());
    if let Some(v) = text.lines().find_map(|l| l.strip_prefix(&tag)) {
        return v.to_string();
    }
    let v = Command::new(bin).arg("--version").stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().ok().and_then(|o| String::from_utf8_lossy(&o.stdout).lines().next().map(|l| l.trim_start_matches("Blender").trim().to_string())).unwrap_or_default();
    let _ = fs::create_dir_all(cache.parent().unwrap());
    let _ = fs::write(&cache, format!("{text}{tag}{v}\n"));
    v
}

/// フォルダ名に使える key(Windows 形式のディスク(NTFS・exFAT)では「:」「/」などが使えない)
pub fn safe_key(key: &str) -> String {
    key.chars().map(|c| if matches!(c, ':' | '/' | '\\' | '*' | '?' | '"' | '<' | '>' | '|') { '-' } else { c }).collect()
}

/// /proc から、今動いている blender の場所
pub fn running_bins() -> HashSet<PathBuf> {
    let mut set = HashSet::new();
    let Ok(rd) = fs::read_dir("/proc") else { return set };
    for e in rd.flatten() {
        let name = e.file_name();
        if !name.to_string_lossy().bytes().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if let Ok(exe) = fs::read_link(e.path().join("exe")) {
            if exe.file_name().is_some_and(|n| n == "blender") {
                set.insert(exe);
            }
        }
    }
    set
}

// ---------- 重い物(背景の糸で読む) ----------

/// ディスクの空きと全体
pub fn disk(path: &str) -> Option<(u64, u64)> {
    let o = Command::new("df").args(["-B1", "--output=avail,size", path]).output().ok()?;
    let text = String::from_utf8_lossy(&o.stdout);
    let mut it = text.lines().nth(1)?.split_whitespace().filter_map(|x| x.parse().ok());
    Some((it.next()?, it.next()?))
}

// ---------- ギャラリー ----------

#[derive(Clone, Debug)]
pub struct Media {
    pub path: PathBuf,
    pub video: bool,
    pub caption: String,
    /// 連番の絵(動画にする元)。path はその動画の置き場所で、まだ無いこともある
    pub frames: Vec<PathBuf>,
}

/// 連番を動画にした物の置き場所。元の絵は消さない
pub fn seq_dir() -> &'static str {
    &places().seq
}
/// レンダリング予約の出力(<日付>/<時刻> <.blend の名前> [<ビルドの key>]/)
pub fn render_dir() -> &'static str {
    &places().render
}
/// この枚数から連番として動画にする
const SEQ_MIN: usize = 10;

/// 名前の末尾の数字を外した頭(frame_0012.png → "frame_")
fn seq_key(p: &Path) -> Option<(String, String)> {
    let stem = p.file_stem()?.to_string_lossy().into_owned();
    let head = stem.trim_end_matches(|c: char| c.is_ascii_digit());
    (head.len() < stem.len()).then(|| (head.to_string(), p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default()))
}

fn seq_media(frames: Vec<PathBuf>, ts: &mut i64) -> Media {
    let last = frames.iter().map(|f| mtime(f)).max().unwrap_or(0);
    *ts = (*ts).max(last);
    let key = format!("{}|{}|{}", frames[0].display(), frames.len(), last);
    let h = key.bytes().fold(14695981039346656037u64, |a, b| (a ^ b as u64).wrapping_mul(1099511628211));
    let caption = format!("連番 {} 枚を動画にした物", frames.len());
    Media { path: PathBuf::from(format!("{}/{h:016x}.mp4", seq_dir())), video: true, caption, frames }
}

/// 名前に「120fps」などがあればその速さ、無ければ 24
fn seq_fps(frames: &[PathBuf]) -> u32 {
    let text = frames[0].to_string_lossy().to_lowercase();
    text.match_indices("fps")
        .filter_map(|(i, _)| {
            let d: String = text[..i].chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
            d.parse().ok()
        })
        .find(|f| (1..=240).contains(f))
        .unwrap_or(24)
}

/// 連番を mp4 にする(NVENC。CPU の x264 には落とさない)。できたら true
pub fn encode_seq(m: &Media) -> bool {
    if m.path.is_file() {
        return true;
    }
    let Some(first) = m.frames.first() else { return false };
    let Ok((w0, h0)) = image::image_dimensions(first) else { return false };
    let k = (1920.0 / w0 as f32).min(1.0);
    let (w, h) = (((w0 as f32 * k) as u32 / 2 * 2).max(2), ((h0 as f32 * k) as u32 / 2 * 2).max(2));
    if fs::create_dir_all(seq_dir()).is_err() {
        return false;
    }
    let fps = seq_fps(&m.frames);
    let list = m.path.with_extension(format!("{}.list", std::process::id()));
    let tmp = m.path.with_extension(format!("{}.tmp.mp4", std::process::id()));
    let mut text = String::new();
    for f in m.frames.iter().chain(m.frames.last()) {
        text.push_str(&format!("file '{}'\nduration {:.6}\n", f.display().to_string().replace('\'', "'\\''"), 1.0 / fps as f64));
    }
    if fs::write(&list, text).is_err() {
        return false;
    }
    let vf = format!("scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,format=yuv420p");
    let ok = Command::new("nice")
        .args(["-n", "15", "ffmpeg", "-nostdin", "-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i"])
        .arg(&list)
        .args(["-vf", &vf, "-r", &fps.to_string(), "-c:v", "h264_nvenc", "-preset", "p5", "-cq", "23", "-movflags", "+faststart"])
        .arg(&tmp)
        .stdin(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    let _ = fs::remove_file(&list);
    if ok && fs::rename(&tmp, &m.path).is_ok() {
        return true;
    }
    let _ = fs::remove_file(&tmp);
    false
}

#[derive(Clone, Debug)]
pub struct Album {
    pub title: String,
    pub dir: PathBuf,
    pub ts: i64,
    pub note: String,
    pub items: Vec<Media>,
    /// 手で置いた説明つきの絵(フォルダの名前)
    pub curated: Option<String>,
}

const IMAGE_EXT: [&str; 3] = ["png", "jpg", "jpeg"];
const VIDEO_EXT: [&str; 4] = ["mp4", "mkv", "webm", "mov"];

fn mtime(p: &Path) -> i64 {
    fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// 同じフォルダに絵が多い(連番)時は 1 枚だけにする
fn collect_media(dir: &Path, depth: u32, out: &mut Vec<Media>, ts: &mut i64) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let (mut images, mut subs) = (vec![], vec![]);
    for e in rd.flatten() {
        let p = e.path();
        let Ok(t) = e.file_type() else { continue };
        if t.is_symlink() {
            continue;
        }
        if t.is_dir() {
            // 場面から抜き出した材質の絵(<名前>.images)は結果ではないので出さない
            if !p.to_string_lossy().ends_with(".images") {
                subs.push(p);
            }
            continue;
        }
        let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
        if VIDEO_EXT.contains(&ext.as_str()) {
            *ts = (*ts).max(mtime(&p));
            let caption = fs::read_to_string(p.with_extension("txt")).unwrap_or_default().trim().to_string();
            out.push(Media { path: p, video: true, caption, frames: vec![] });
        } else if IMAGE_EXT.contains(&ext.as_str()) {
            images.push(p);
        }
    }
    images.sort();
    // 連番(同じ頭で SEQ_MIN 枚以上)は 1 本の動画にまとめる
    let mut groups: HashMap<(String, String), Vec<PathBuf>> = HashMap::new();
    for p in &images {
        if let Some(k) = seq_key(p) {
            groups.entry(k).or_default().push(p.clone());
        }
    }
    let mut seqs: Vec<Vec<PathBuf>> = groups.into_values().filter(|v| v.len() >= SEQ_MIN).collect();
    seqs.sort();
    let in_seq: HashSet<PathBuf> = seqs.iter().flatten().cloned().collect();
    for frames in seqs {
        out.push(seq_media(frames, ts));
    }
    let rest: Vec<PathBuf> = images.into_iter().filter(|p| !in_seq.contains(p)).collect();
    let many = rest.len() > 30;
    for p in rest.into_iter().take(if many { 1 } else { 30 }) {
        *ts = (*ts).max(mtime(&p));
        let caption = fs::read_to_string(p.with_extension("txt")).unwrap_or_default().trim().to_string();
        out.push(Media { path: p, video: false, caption, frames: vec![] });
    }
    if depth > 0 {
        subs.sort();
        for s in subs {
            collect_media(&s, depth - 1, out, ts);
        }
    }
}

fn album_note(dir: &Path) -> String {
    for n in ["説明.md", "README.md", "結果メモ.md"] {
        let Ok(text) = fs::read_to_string(dir.join(n)) else { continue };
        let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("---") && !l.contains(": ")).take(4).collect();
        if !lines.is_empty() {
            return lines.join("\n");
        }
    }
    String::new()
}

fn album(dir: &Path, title: String, curated: Option<String>) -> Option<Album> {
    let (mut items, mut ts) = (vec![], 0);
    collect_media(dir, 4, &mut items, &mut ts);
    if items.is_empty() {
        return None;
    }
    items.sort_by_key(|m| !m.video);
    items.truncate(60);
    choose_cover(&mut items);
    Some(Album { title, dir: dir.to_path_buf(), ts, note: album_note(dir), items, curated })
}

/// 表紙を選ぶ: 動画が無ければ、比べの横長や図ではなく 16:9 に近い絵を先頭へ
fn choose_cover(items: &mut [Media]) {
    if items.first().is_none_or(|m| m.video) {
        return;
    }
    let good = items.iter().take(40).position(|m| image::image_dimensions(&m.path).is_ok_and(|(w, h)| w >= 640 && (1.3..=2.2).contains(&(w as f32 / h.max(1) as f32))));
    if let Some(i) = good {
        items.swap(0, i);
    }
}

/// ギャラリーの除外の一覧(フォルダのパスの一部)
fn excluded() -> Vec<String> {
    fs::read_to_string(crate::places::config_dir().join("ギャラリーの除外.txt"))
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

fn sub_dirs(dir: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir).map(|r| r.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect()).unwrap_or_default();
    v.sort();
    v
}

fn name_of(p: &Path) -> String {
    p.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default()
}

/// 今まで取ってきた絵と動画を、フォルダごとの組にする(読むだけ)
pub fn gallery() -> Vec<Album> {
    let mut out = vec![];
    let pl = places();
    for d in sub_dirs(&pl.gallery) {
        let n = name_of(&d);
        out.extend(album(&d, n.clone(), Some(n)));
    }
    for day in pl.gallery_days.iter().flat_map(|r| sub_dirs(r)) {
        let ts = name_time(&name_of(&day));
        for d in sub_dirs(&day.to_string_lossy()) {
            let n = name_of(&d);
            let t = n.split_once(' ').map(|x| x.1.to_string()).unwrap_or(n);
            out.extend(album(&d, t, None).map(|a| dated(a, ts)));
        }
    }
    for day in sub_dirs(render_dir()) {
        for d in sub_dirs(&day.to_string_lossy()) {
            out.extend(album(&d, format!("予約 {}", name_of(&d)), None));
        }
    }
    for (label, root) in &pl.gallery_groups {
        for d in sub_dirs(root) {
            out.extend(album(&d, format!("{label} {}", name_of(&d)), None));
        }
    }
    for r in &pl.gallery_dirs {
        let p = PathBuf::from(r);
        out.extend(album(&p, name_of(&p), None));
    }
    let skip = excluded();
    out.retain(|a: &Album| {
        let d = a.dir.to_string_lossy();
        !skip.iter().any(|s| d.contains(s.as_str()))
    });
    out.sort_by(|a, b| b.curated.is_some().cmp(&a.curated.is_some()).then(b.ts.cmp(&a.ts)));
    out
}

/// 組の日付を、フォルダの名前の日付にする(2026-11-09 の整理で EXR から作った動画は、ファイルの時刻が変換の時刻になった)
fn dated(mut a: Album, ts: Option<i64>) -> Album {
    if let Some(t) = ts {
        a.ts = t;
    }
    a
}

/// 名前の頭の日付: 2026-11-05 か 20261026-0055
fn name_time(name: &str) -> Option<i64> {
    let digits: String = name.chars().take(13).filter(|c| c.is_ascii_digit()).collect();
    let d = |r: std::ops::Range<usize>| digits.get(r).and_then(|x| x.parse::<i64>().ok());
    let (y, m, day) = (d(0..4)?, d(4..6)?, d(6..8)?);
    if !(2000..2100).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&day) {
        return None;
    }
    let (hh, mm) = (d(8..10).unwrap_or(0), d(10..12).unwrap_or(0));
    // 暦の日付から 1970-01-01 からの日数へ
    let yy = if m <= 2 { y - 1 } else { y };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + hh * 3600 + mm * 60 - crate::tz_offset())
}

/// 小さな絵を作る(~/.cache/falcon-launcher/thumbs)。作れなければ None。
pub fn make_thumb(path: &Path, video: bool) -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var("HOME").ok()?).join(".cache/falcon-launcher/thumbs");
    fs::create_dir_all(&dir).ok()?;
    let key = format!("2|{}|{}", path.display(), mtime(path));
    let h = key.bytes().fold(14695981039346656037u64, |a, b| (a ^ b as u64).wrapping_mul(1099511628211));
    let out = dir.join(format!("{h:016x}.jpg"));
    if out.is_file() {
        return Some(out);
    }
    if video {
        let ok = Command::new("nice").args(["-n", "15", "ffmpeg", "-y", "-loglevel", "error", "-ss", "0.3", "-i"]).arg(path).args(["-frames:v", "1", "-vf", "scale=512:-2", "-q:v", "4"]).arg(&out).status().map(|s| s.success()).unwrap_or(false);
        return (ok && out.is_file()).then_some(out);
    }
    // 短い辺を残す(横に長い比べの絵は、左の 1 枚を切り出して表紙にする)
    let src = image::open(path).ok()?;
    let wide = src.width() as f32 / src.height().max(1) as f32 > 16.0 / 9.0;
    let img = if wide { src.thumbnail(2048, 288) } else { src.thumbnail(512, 1024) }.to_rgb8();
    img.save(&out).ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 場所を足す・外す・同じ本体を 2 回出さない(HOME を作り物に替えるので、HOME を使う試験はここにまとめる)
    #[test]
    fn places_added_by_hand() {
        let home = std::env::temp_dir().join(format!("falcon-launcher-test-{}", std::process::id()));
        std::env::set_var("HOME", &home);
        std::env::remove_var("XDG_DATA_HOME");
        let touch = |p: &Path, t: &str| {
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, t).unwrap();
        };
        let falcon = home.join("my build");
        touch(&falcon.join("bin/blender"), "");
        touch(&falcon.join("bin/5.3/scripts/addons_core/neural_render/__init__.py"), "bl_info = {\n    \"version\": (0, 7, 4),\n}\n");
        let official = home.join("Applications/blender-5.3.1-linux-x64");
        touch(&official.join("blender"), "");

        // ビルド先・その中の bin・本体のファイルのどれを渡しても、同じ場所になる
        assert_eq!(add_place("~/my build"), Ok(falcon.clone()));
        assert!(add_place(&format!("'{}'", falcon.join("bin").display())).is_err_and(|e| e.contains("もう足して")));
        assert!(add_place(&falcon.join("bin/blender").display().to_string()).is_err_and(|e| e.contains("もう足して")));
        assert!(add_place("~/none").is_err());
        assert!(add_place("my build").is_err());

        let mine = |b: &[Build]| b.iter().filter(|b| b.dir.starts_with(&home)).map(|b| (b.title.clone(), b.official)).collect::<Vec<_>>();
        assert_eq!(mine(&builds()), [("Falcon Engine 0.7.4".to_string(), false), ("Blender 5.3.1".to_string(), true)]);
        // 自動で見つかる物を手でも足した時は 1 つだけ
        add_place(&official.display().to_string()).unwrap();
        assert_eq!(mine(&builds()).len(), 2);
        remove_place(&falcon).unwrap();
        assert_eq!(mine(&builds()), [("Blender 5.3.1".to_string(), false)]);
        assert!(falcon.join("bin/blender").is_file());
        fs::remove_dir_all(&home).unwrap();
    }
}
