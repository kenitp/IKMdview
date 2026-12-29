# IkMdView アーキテクチャ設計

## 1. 技術選定

| 用途 | 採用 | 理由 |
| --- | --- | --- |
| GUI | eframe / egui 0.35 (Glow) | 即時モードで状態管理が単純。wgpu より大幅に省メモリ |
| Markdown パーサ | pulldown-cmark 0.13 (`default-features = false`) | Pure Rust で高速・小サイズ。GFM テーブル・タスクリスト・取り消し線に対応 |
| フォント読込 | memmap2 0.9 | システムフォントをメモリマップして `'static` 共有し、プライベートメモリを抑える |
| ダイアログ | rfd 0.17 | OS 標準のファイル選択 |
| 枠なしウィンドウ | raw-window-handle 0.6 | Windows で `WS_CAPTION` を除去し、DWM タイトルバーを消す |
| 更新の HTTP / 検証 | Windows は WinHTTP。Linux は ureq 2.9 (`tls`) + sha2 + flate2 | Windows は追加依存なし、Linux も軽量な同期クライアントで SHA-256 検証と tar.gz 展開を行う |
| インストーラ | Inno Setup 6 | Windows の単一インストーラ配布。Linux は `.deb` と `.tar.gz` |

非同期ランタイム (`tokio`)、画像デコーダ、シンタックスハイライト辞書 (`syntect`)、ファイル監視デーモン (`notify`) は導入しない。バイナリサイズと常駐メモリを最小限に抑えるためである。

## 2. レイヤー構成

```
app (オーケストレーション: タブ、ショートカット、ドロップ、自動再読込、ダイアログ)
 |-- ui        プレゼンテーション層 (egui 描画と入力)
 |-- document  アプリケーション層 (1 タブ = ファイル状態、再読込判定、パース済み AST)
 |-- markdown  コア層 (pulldown-cmark による GFM パース、AST、TOC、アンカー、検索)
 |-- diagram   コア層 (Mermaid / PlantUML の軽量パーサと図モデル)
 |-- settings  独立モジュール (設定の永続化)
 |-- launch    独立モジュール (起動引数の解決)
 |-- instance  独立モジュール (単一インスタンス転送)
 |-- browser   独立モジュール (http(s) URL を OS ブラウザで開く)
 |-- frame     独立モジュール (OS タイトルバーの除去)
 `-- update    独立モジュール (最新 Release の確認と適用)
```

依存は上から下への一方向とする。

- `markdown` と `document` は `egui` を含む UI 要素に一切依存しない。
- `settings`、`launch`、`browser`、`frame` は他モジュールに依存しない (`instance` は `launch::Launch` のみ参照する)。
- `ui` コンポーネントは状態を直接変更せず、結果 (`*Action` / `*Result`) を返して `app` が処理する。

## 3. モジュール

| パス | 役割 |
| --- | --- |
| `main.rs` | `--version` 処理、単一インスタンス接続、ウィンドウ設定と起動 (Glow レンダラ) |
| `launch.rs` | 起動引数 (`ikmdview [file ...]`) の解決と Windows verbatim プレフィックス除去 |
| `instance.rs` | 単一インスタンス待受・転送 (Windows は名前付きパイプ、Linux は unix socket) |
| `frame.rs` | OS タイトルバー除去 (Windows で winit ウィンドウから `WS_CAPTION` を外す) |
| `browser.rs` | `http://` / `https://` URL を OS ブラウザで開く (Windows は `ShellExecuteW`、Linux は `xdg-open`) |
| `update.rs` | 最新 Release の確認、SHA-256 検証付きダウンロード、`Ver.Up` で始める更新。`app` だけが使う |
| `settings.rs` | `Settings` の読み書き (`key = value`) |
| `markdown.rs` | GFM パース、`Document` / `Block` / `Span` AST、見出し TOC、一意なアンカー生成、ブロック検索 |
| `diagram.rs` | Mermaid (`flowchart` / `sequenceDiagram` / `stateDiagram`)・PlantUML (シーケンス図・状態遷移/フロー図) の依存ゼロパーサ |
| `document.rs` | `TabDocument` (読込、メタデータ比較による自動再読込、相対リンク解決)、同フォルダの Markdown 一覧 |
| `app.rs` | 全体状態、タブ管理、ショートカット、ファイルドロップ、自動再読込タイマー、リンク遷移 |
| `ui/theme.rs` | Dark (Tokyo Night) / Light の `Palette` 定数と egui スタイル適用 |
| `ui/fonts.rs` | システムフォントの `memmap2` 読み込みと `Proportional` / `Monospace` 登録 |
| `ui/chrome.rs` | 枠なしウィンドウの 8 方向リサイズ端 |
| `ui/widgets.rs` | 共通ウィジェット (`section_header`, `flat_button`, `active_button`, `primary_button`) |
| `ui/tabbar.rs` | カスタムタブバー (ウィンドウ移動、タブ並び替え、操作ボタン、ウィンドウ制御) |
| `ui/sidebar.rs` | アウトライン (TOC) と同フォルダの Markdown 一覧 |
| `ui/viewer.rs` | Markdown レンダラ、仮想スクロールのソース表示、検索バー、ウェルカム画面 |
| `ui/diagram.rs` | `egui::Painter` による Mermaid / PlantUML のレイアウト計算とベクタ描画 |
| `ui/settings_dialog.rs` | 設定ダイアログ |

## 4. データフロー

### 4.1 読み込みと描画

1. ファイルを開くと `TabDocument::open` がテキストを読み込み、`markdown::parse` で `Document` AST を 1 回だけ構築する。
2. 毎フレームの描画 (`ui::viewer::show_document`) は事前パース済みの `Block` 配列を走査して `egui` ウィジェットへ変換する。フレームごとの再パースは行わない。
3. リンクを含まない段落・見出し・テーブルセルは `LayoutJob` 1 つにまとめて描画し、レイアウトコストを抑える。
4. ソース表示モードは `ScrollArea::show_rows` を使い、画面に見えている行だけを描画する。

### 4.2 自動再読込

- `app::check_auto_reload` は自動再読込が有効かつタブが開いているときのみ、`800ms` 間隔でアクティブタブの `fs::metadata` (`modified` と `len`) を確認する。
- 変化があったときだけファイルを再読込して `Document` を更新し、検索キャッシュを無効化する。

### 4.3 検索とナビゲーション

- 検索クエリ変更時のみ `Document::matching_blocks` を再計算し、結果を `(tab_id, query, source_len)` でキャッシュする。
- アウトラインクリック・検索移動・`#anchor` リンクはすべて `TabDocument::scroll_to_block` へブロック番号を渡し、次フレームで該当ブロックに `scroll_to_me` を適用する。

## 5. 主要な設計判断

- **省メモリ**:
  - Glow レンダラのみを有効にし、wgpu を除外する。
  - フォントは `memmap2` でマップして `'static` として egui に渡し、複製しない。Windows では和文と欧文のベースラインを揃えるため Yu Gothic UI / Meiryo UI を優先する。
  - `pulldown-cmark` の結果を軽量な独自 AST へ変換することで、高機能だが重い外部 Markdown ウィジェットやシンタックスハイライト辞書を不要にした。
- **枠なしウィンドウ**: タブバーの空き領域をドラッグ移動に割り当て、端のドラッグは `BeginResize` で OS に委ねる。Windows では winit がスタイル更新で戻す `WS_CAPTION` を毎フレーム検査して外し直す。
- **単一インスタンス**: Windows はログオンセッション単位の名前付きパイプ、Linux は `XDG_RUNTIME_DIR` 配下の unix socket を使う。後続プロセスは `open <path>` 行を送って即終了し、既存インスタンスがタブを追加して前面に出る。

## 6. ビルドと配布

バージョンの正は `Cargo.toml` の `version` である。`scripts/version.sh` と `scripts/build-installer.ps1` はここから読む。

- `build.rs` は Windows 向けビルドで `assets/icon.ico` と `CARGO_PKG_VERSION` からリソースを埋め込む。ウィンドウアイコンは `assets/icon-64.rgba`、Linux パッケージアイコンは `assets/icon-64.png` / `assets/icon-256.png`。
- release プロファイル: `opt-level = "s"`、LTO、`codegen-units = 1`、strip。
- apt リポジトリ (GitHub Pages):
  - 公開鍵は `packaging/linux/apt/ikmdview.gpg`。秘密鍵はリポジトリに入れず、GitHub secret `APT_GPG_PRIVATE_KEY` に置く。鍵の作成は `scripts/generate-apt-key.sh`。
  - `scripts/apt-repo.sh` が `pool/` / `dists/stable/` と署名 (`InRelease` / `Release.gpg`) を組み立て、`gh-pages` ブランチから配信する (`https://kenitp.github.io/IKMdview`)。
- GitHub Actions:
  - `build.yml`: push / PR で Windows・Ubuntu (最新 LTS / 次期 LTS) の clippy とテストを実行する。
  - `package.yml`: 共通のビルド・テスト・パッケージング処理。
  - `release.yml`: `main` で `version` が変わり `v<version>` Release が未作成のときにタグを作成し、Windows インストーラ・Linux `.deb` / `.tar.gz` を添付して Release を公開する。続けて `apt` ジョブが `.deb` を `gh-pages` の apt リポジトリへ取り込む。
