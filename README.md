# Falcon Launcher

[Falcon Engine](https://github.com/Relrei/Falcon-Engine) を使う人を支えるための、Linux 用のソフトです。

- Blender でレンダリングしたいシーンや範囲を決めて送ると、シーンごとに分けて順にレンダリングできます(レンダリングの予約)。
- 手元の Falcon Engine と公式の Blender を、ここから起動できます。
- 描いた絵と動画を、まとめて見られます。

Falcon Engine が無くても、公式の Blender だけで使えます。

ランチャーは Falcon Engine を取ってくることも、ビルドすることもしません(v0.2.0 まではできました)。
ビルドの手順は [Falcon Engine の docs/BUILD.md](https://github.com/Relrei/Falcon-Engine/blob/main/docs/BUILD.md) にあります。

## 詳細

- **レンダリングの予約**: `.blend` を一覧に並べ、上から順にバックグラウンドで描きます。
  シーンごとに CPU のコア数・RAM の上限・VRAM の上限を決められます(決めていない物は全体の設定)。描いている間は、残りの時間と終わる時刻を出します。
- **Blender との連携**: 同梱のアドオン「Falcon Launcher Link」を入れると、Blender の出力のプロパティの「ランチャーに登録」で予約の一覧へ送れます。
  送る時に、そのシーンだけのサンプル数とデノイザー(OpenImageDenoise・OptiX。Falcon Engine では DLSS も)を、同じパネルで決められます。
- **ライブラリ**: 描いた絵と動画を、期間ごと(1 週間〜1 年)・組ごと・シーンごとにまとめて並べます。横の枚数も変えられます。連番の絵は動画にまとめて見られます。
  拡大表示では、ホイールで拡大・ドラッグで移動・ダブルクリックか Home で全体・`1` で等倍。動画は再生バー・倍速(0.25〜4 倍)・1 コマ送り(`,` `.`)で見られます。
- **アドオン**: どの Blender の版(`~/.config/blender/<版>/`)に、どのアドオンや拡張が、どの版で入っているかを表で見られます。Blender に同梱のアドオンも出します。
- **起動**: 手元の Blender を選んで起動します。最近開いた `.blend` を、選んだ Blender で開けます。
  - 公式の Blender は自動で見つけます(`~/Applications`・`~/Downloads`・`~/.local/opt`・`/opt` の `blender-*`、`/usr/bin`・snap・Steam・flatpak)。
  - ビルドした Falcon Engine は、「設定」の「場所を足す」で、ビルド先のフォルダ(`bin/blender` がある所)を足します。いくつでも足せます。
- **新しい版のお知らせ**: 起動の時と 3 時間ごとに、Falcon Engine の GitHub のタグを見ます。手元の物より新しい版があればホームに出し、押すとリリースの頁を開きます。

## 要る物

- Linux(X11 か Wayland)。予約の RAM の上限には systemd(`systemd-run --user`)を使います。
- Rust(`cargo`)。
- ffmpeg と ffprobe(ライブラリで動画を見る時と、連番の絵を動画にまとめる時。まとめる時は NVIDIA の NVENC を使います)。
- 字体(無くても動きます。無い時は Noto Sans CJK などで出ます):
  Inter、IBM Plex Sans JP、JetBrainsMono Nerd Font(Propo と無印)。
  `~/.local/share/fonts`・`/usr/share/fonts`・`~/.local/share/falcon-launcher/fonts` から名前で探します。

## ビルドする・起動する

```sh
git clone --branch Falcon-Launcher-v0.2.0 https://github.com/Relrei/Falcon-Launcher.git && cd Falcon-Launcher && ./install.sh
```

`install.sh` は、Rust(cargo)の有無を確かめ、無ければ公式の rustup で入れるかを聞きます。そのあとランチャーをビルドし、アプリのメニューへの登録を聞きます。管理者の権限は使いません。
Falcon Engine を使う時は、ランチャーの「設定」で、ビルドした Falcon Engine の場所を足します。

## 置き場の設定

ランチャーが書く物は `~/.local/share/falcon-launcher/`、設定は `~/.config/falcon-launcher/` に置きます。
置き場を変える時は `~/.config/falcon-launcher/場所.tsv` に「キー<TAB>パス」で書きます(`~` が使えます。書いていない物はデフォルトのまま)。

| キー | 中身 | デフォルト |
|---|---|---|
| `falcon_build` | Falcon Engine の場所(`bin/blender` がある所)。画面の「場所を足す」でも足せます | v0.2.0 までのランチャーでビルドした場所 |
| `falcon_repo` | 新しい版を見る置き場 | `https://github.com/Relrei/Falcon-Engine.git` |
| `dlss_runtime` | 起動の時に `FALCON_DLSS_RUNTIME_PATH` で渡す DLSS ランタイムの置き場 | v0.2.0 までのランチャーで置いた DLSS SDK の `lib/Linux_x86_64/rel`。無ければ渡しません |
| `render` | 予約で描いた絵 | `~/.local/share/falcon-launcher/レンダリング` |
| `seq` | 連番を動画にした物 | `~/.local/share/falcon-launcher/連番の動画` |
| `gallery` | 手で置く絵(フォルダごとに 1 組) | `~/.local/share/falcon-launcher/ギャラリー` |
| `blender_search` | 公式の Blender を探す所に足す所(`:` で区切る) | なし |
| `disk` | 空きを出すディスク | `render` |
| `fonts` | 字体を探す所に足す所(`:` で区切る) | なし |

「場所を足す」で足した物は `~/.config/falcon-launcher/足した Blender.txt` に、1 行に 1 つずつ入ります。

## 許諾

- ランチャー: MIT License([LICENSE](LICENSE))
- `addon/falcon_launcher_link.py`(Blender のアドオン): GPL-2.0-or-later(Blender のアドオンのため)
- 使っている部品: [egui・eframe](https://github.com/emilk/egui)(MIT か Apache-2.0)、[image](https://github.com/image-rs/image)(MIT か Apache-2.0)ほか(`Cargo.lock`)

Blender は Blender Foundation の商標です。NVIDIA・DLSS・OptiX・CUDA は NVIDIA Corporation の商標です。
このランチャーは個人で作っている物で、Blender Foundation・NVIDIA とは関係がありません。
不具合は [Issues](../../issues) へお願いします(公式の Blender へは送らないでください)。
