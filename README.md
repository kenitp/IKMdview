# IkMdView

Rust 製の軽量タブ型 Markdown ビューア (Windows / Linux)。

- GFM (GitHub Flavored Markdown) 対応: 見出し、表、タスクリスト、取り消し線、コードブロック、引用、リンク
- Mermaid / PlantUML ダイアグラムの軽量ネイティブ描画 (フローチャート、シーケンス図、状態遷移図。WebView 不使用・図 / ソース切替対応)
- サイドバーの見出しアウトライン (TOC) と同フォルダ内の Markdown ファイル一覧
- 外部エディタでの保存に追従する自動再読込
- ページ内検索 (`Ctrl+F`) とソース表示切替 (`Ctrl+U`)
- ダーク (Tokyo Night) / ライトテーマ切替、ズーム (`Ctrl+ホイール`)
- 単一インスタンス動作: コマンドラインやファイル関連付けから追加ファイルを開くと既存のウィンドウにタブを追加する
- リリースビルドは GitHub の最新リリースを確認する。`Ver.Up` で更新し、設定からすぐ確認できる

## ビルド

バージョンは `Cargo.toml` の `version`。

```sh
cargo build --release
```

Windows インストーラ (Inno Setup 6):

```powershell
.\scripts\build-installer.ps1  # target\installer\IkMdView-<version>-setup.exe
```

Linux パッケージ (`dpkg-dev` が必要):

```sh
./scripts/package-linux.sh
# target/dist/IkMdView-<version>-linux-<arch>.deb
# target/dist/IkMdView-<version>-linux-<arch>.tar.gz
```

ローカル `.deb`:

```sh
sudo apt install ./IkMdView-<version>-linux-x86_64.deb
```

GitHub Pages の apt リポジトリ (Release 後に更新):

```sh
sudo mkdir -p /etc/apt/keyrings
sudo curl -fsSL -o /etc/apt/keyrings/ikmdview.gpg \
  https://kenitp.github.io/IKMdview/ikmdview.gpg
echo "deb [signed-by=/etc/apt/keyrings/ikmdview.gpg] https://kenitp.github.io/IKMdview stable main" \
  | sudo tee /etc/apt/sources.list.d/ikmdview.list
sudo apt update
sudo apt install ikmdview
# 以降
sudo apt update && sudo apt upgrade
```

## ドキュメント

- [機能仕様](docs/00_spec/functional_spec.md)
- [アーキテクチャ設計](docs/01_design/architecture.md)
