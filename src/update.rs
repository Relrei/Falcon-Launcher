//! 新しい版のお知らせ: Falcon Engine の公開の置き場のタグを見て、手元の版より新しければ知らせる。
//! 取ってくること・ビルドすることはしない(押すとリリースの頁を開くだけ)。

use super::*;

/// 公開の置き場。場所.tsv の falcon_repo で替えられる
const REPO: &str = "https://github.com/Relrei/Falcon-Engine.git";
/// 版のタグの頭(タグ Falcon-Engine-v0.7.0)
const TAG_PREFIX: &str = "Falcon-Engine-v";
/// 置き場を見る間合い(git ls-remote を 1 回するだけ)
const EVERY: Duration = Duration::from_secs(3 * 3600);

type Ver = (u32, u32, u32);

fn repo() -> String {
    let r = &places::places().falcon_repo;
    if r.is_empty() { REPO.into() } else { r.clone() }
}

/// "0.7.0" や "Falcon-Engine-v0.7.0" → (0, 7, 0)。3 つの数でない物は版と見ない
fn parse_ver(s: &str) -> Option<Ver> {
    let v = s.strip_prefix(TAG_PREFIX).unwrap_or(s);
    let n: Vec<u32> = v.split('.').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    (n.len() == 3).then(|| (n[0], n[1], n[2]))
}

fn text(v: Ver) -> String {
    format!("{}.{}.{}", v.0, v.1, v.2)
}

/// git ls-remote の出力から、一番新しい版
fn newest(out: &str) -> Option<Ver> {
    out.lines().filter_map(|l| l.split('\t').nth(1)?.strip_prefix("refs/tags/")).filter(|t| t.starts_with(TAG_PREFIX)).filter_map(parse_ver).max()
}

fn ask() -> Option<Ver> {
    let o = Command::new("git").args(["ls-remote", "--tags", "--refs"]).arg(repo()).env("GIT_TERMINAL_PROMPT", "0").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    newest(&String::from_utf8_lossy(&o.stdout))
}

/// 見回りの控え
#[derive(Default)]
pub struct Watch {
    latest: Option<Ver>,
    checked: Option<Instant>,
    rx: Option<Receiver<Option<Ver>>>,
}

impl Watch {
    /// 起動した時と 3 時間ごとに見る(背景の糸で。つながらない時は何も出さない)
    pub fn poll(&mut self, ctx: &egui::Context) {
        if self.rx.is_none() && self.checked.is_none_or(|t| t.elapsed() > EVERY) {
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(ask());
                ctx.request_repaint();
            });
            self.rx = Some(rx);
            self.checked = Some(Instant::now());
        }
        if let Some(r) = self.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.rx = None;
            self.latest = r.or(self.latest);
        }
    }

    /// 手元のどの Falcon Engine よりも新しい版があれば (新しい版, 今の版, リリースの頁)
    pub fn notice(&self, builds: &[Build]) -> Option<(String, String, String)> {
        let mine = builds.iter().filter_map(|b| b.falcon.as_deref().and_then(parse_ver)).max()?;
        let latest = self.latest.filter(|l| *l > mine)?;
        let page = format!("{}/releases/tag/{TAG_PREFIX}{}", repo().trim_end_matches(".git"), text(latest));
        Some((text(latest), text(mine), page))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_tag() {
        let out = "a\trefs/tags/Falcon-Engine-v0.7.4\nb\trefs/tags/v0.6-demo\nc\trefs/tags/Falcon-Engine-v0.10.0\nd\trefs/tags/Falcon-Engine-v0.8\n";
        assert_eq!(newest(out), Some((0, 10, 0)));
        assert_eq!(newest(""), None);
    }
}
