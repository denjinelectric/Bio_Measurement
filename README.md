# Bio_Measurement

サークル **迅生出版**（電迅 / `@denjin_electric`）が制作する生体電位計測関連の同人誌・ハードウェア・ファームウェア・計測ソフトウェアを公開するリポジトリです。

現在は技術同人誌 **『生体電位工作１』**（2026-12-30 C109 頒布予定・B5 82P）の本誌で紙幅や更新性の都合から Web 公開とした **組み立てガイド・動作確認／FAQ・BOM／調達情報・KiCad／ガーバー・LTspice・ファームウェア・Windows ネイティブ計測アプリ `ExGView`** を収録しています。

> **安全上のご注意（非医療用途）**: 本リポジトリのハードウェア・ファームウェア・ソフトウェアはすべて **研究・教育・趣味目的の電子工作ツール** です。医療上の診断・治療には使用できません。人体へ電極を装着する際は、必ず **バッテリー駆動 PC 等の商用電源から絶縁された環境** をご使用ください。

---

## ダウンロード方法

GitHub が初めての方でも、アカウント登録や Git のインストールなしでそのままダウンロードできます。

### 方法 1：`ExGView` 計測アプリ＋ファームウェア一式（おすすめ）

実行ファイル・ファームウェア・説明書・ライセンス表示を 1 つの ZIP（**`ExGView_win64.zip` / 約 4.8 MB**）にまとめて **GitHub Releases** で配布しています。

- **1 クリック直接ダウンロード**: [**`ExGView_win64.zip`（最新版）**](https://github.com/denjinelectric/Bio_Measurement/releases/latest/download/ExGView_win64.zip)
- **Releases ページ（バージョン一覧・更新内容）**: https://github.com/denjinelectric/Bio_Measurement/releases/latest

1. 上記リンクから `ExGView_win64.zip` をダウンロードします。
2. ZIP ファイルを右クリック → **「すべて展開」** を選び、**ローカルフォルダ**（例：`C:\` 配下やデスクトップなど）へ展開してください。
   - ※ Google Drive / OneDrive などのクラウド同期フォルダ直下から `ExGView.exe` を起動すると、Windows 11 ではカメラ機能が制限される場合があります。ローカルフォルダでの実行をおすすめします。
3. 展開した `ExGView/` フォルダ内の `ExGView.exe` を起動します。初回起動時に「Windows によって PC が保護されました」（SmartScreen）が出た場合は、**「詳細情報」→「実行」** を選択してください（詳細は [`ExGview/USAGE.md`](ExGview/USAGE.md)）。

<details>
<summary><code>ExGView_win64.zip</code> 同梱ファイル一覧（全 8 点）</summary>

- `ExGView.exe`（Windows 64-bit ネイティブ GUI アプリ本体）
- `cat_ears_flasher.exe`（RP2350 ファームウェア書込 CLI ツール）
- `cat_ears_eeg.ino` / `cat_ears_eeg.ino.uf2`（Seeed XIAO RP2350 用ファームウェア）
- `USAGE.md` / `FIRMWARE_USAGE.md`（使い方ガイド）
- `LICENSE.txt` / `THIRD_PARTY_NOTICES.txt`（ライセンス・帰属表示）

</details>

### 方法 2：本誌補足データ（BOM・ステンシル・PDF・計測画像）のダウンロード

- **まとめて保存**: このページ右上の緑色の **`<> Code`** ボタン → **`Download ZIP`** をクリックし、右クリック → **「すべて展開」** で保存できます。
- **必要なファイルだけ保存**: [`STENCIL-cat_ears-Top.zip`](生体電位工作1/hardware/stencil/STENCIL-cat_ears-Top.zip)、[`circuit.pdf`](生体電位工作1/hardware/docs/circuit.pdf)、[`Parts_place.pdf`](生体電位工作1/hardware/docs/Parts_place.pdf)、[`ArtWork.pdf`](生体電位工作1/hardware/docs/ArtWork.pdf)、[`cat_ears_bom.csv`](生体電位工作1/bom/cat_ears_bom.csv) などは、各ファイルのページを開き右上の **ダウンロードボタン（↓ / `Download raw file`）** から個別に保存できます。

### 方法 3：`git clone` で取得（Git 利用者向け）

```bash
git clone https://github.com/denjinelectric/Bio_Measurement.git
```

---

## ディレクトリ構成と詳細ガイド一覧

各ディレクトリに詳細な解説 Markdown と関連データを格納しています。

| ディレクトリ | 解説 | 詳細 Markdown |
| --- | --- | --- |
| [`ExGview/`](ExGview/) | `ExGView` 説明書・`cat_ears_eeg.ino`・ライセンス表示（**実行ファイル `.exe` / `.uf2` 一式は [GitHub Releases](https://github.com/denjinelectric/Bio_Measurement/releases/latest) から ZIP 配布**） | [`ExGview/README.md`](ExGview/README.md) ／ [`USAGE.md`](ExGview/USAGE.md) ／ [`FIRMWARE_USAGE.md`](ExGview/FIRMWARE_USAGE.md) |
| [`生体電位工作1/`](生体電位工作1/) | 『生体電位工作１』補足データ一式の総合目次・目的別スタートガイド | [`生体電位工作1/README.md`](生体電位工作1/README.md) |
| └ [`生体電位工作1/docs/`](生体電位工作1/docs/) | 本誌未収録の組み立て手順（第 13 章相当）・動作確認／トラブルシューティング／FAQ（第 14 章相当）・解説画像 | [`docs/README.md`](生体電位工作1/docs/README.md) ／ [`assembly_guide.md`](生体電位工作1/docs/assembly_guide.md) ／ [`bringup_and_faq.md`](生体電位工作1/docs/bringup_and_faq.md) |
| └ [`生体電位工作1/bom/`](生体電位工作1/bom/) | 全 23 品目・73 点 BOM、秋月一括注文コード、千石補完・電極/スナップ調達ガイド、代替品指針、公式データシート URL | [`bom/README.md`](生体電位工作1/bom/README.md)（CSV: [`cat_ears_bom.csv`](生体電位工作1/bom/cat_ears_bom.csv)） |
| └ [`生体電位工作1/hardware/`](生体電位工作1/hardware/) | `cat_ears` 基板仕様、回路図/部品配置図/アートワーク PDF、**表面ステンシル専用ガーバー**（ステンシルの頒布なし） | [`hardware/README.md`](生体電位工作1/hardware/README.md) |
| └ [`生体電位工作1/measurements/`](生体電位工作1/measurements/) | 本誌収録の **計測結果グラフ全 19 点（高解像度カラー PNG）** — 紙面で潰れた細部を拡大閲覧可能 | [`measurements/README.md`](生体電位工作1/measurements/README.md) |

---

## 目的別クイックリンク

- **ソフトをダウンロードして使う（デモモードあり）**: [**`ExGView_win64.zip`（Releases）**](https://github.com/denjinelectric/Bio_Measurement/releases/latest/download/ExGView_win64.zip) ／ [`ExGview/USAGE.md`](ExGview/USAGE.md)
- **部品を揃えて表面ステンシルを発注する**: [`生体電位工作1/bom/README.md`](生体電位工作1/bom/README.md) ／ [`STENCIL-cat_ears-Top.zip`](生体電位工作1/hardware/stencil/STENCIL-cat_ears-Top.zip)
- **キットを組み立てる**: [`生体電位工作1/docs/assembly_guide.md`](生体電位工作1/docs/assembly_guide.md) ／ [`Parts_place.pdf`](生体電位工作1/hardware/docs/Parts_place.pdf) ／ [`ArtWork.pdf`](生体電位工作1/hardware/docs/ArtWork.pdf)
- **動作確認・ノイズや飽和の切り分け**: [`生体電位工作1/docs/bringup_and_faq.md`](生体電位工作1/docs/bringup_and_faq.md)
- **本誌の計測結果を高解像度カラーで見る**: [`生体電位工作1/measurements/README.md`](生体電位工作1/measurements/README.md)
- **ファームウェアを書く・改造する**: [`ExGview/FIRMWARE_USAGE.md`](ExGview/FIRMWARE_USAGE.md)

---

## 関連リンク・ライセンス

- **サークル / 著者**: 迅生出版 ／ 電迅（X: [`@denjin_electric`](https://x.com/denjin_electric)）
- **頒布・BOOTH**: https://denjin.booth.pm/
- **リポジトリ全体ライセンス**: [`LICENSE`](LICENSE)（MIT License）
- **ExGView ライセンス・帰属表示**: [`ExGview/LICENSE.txt`](ExGview/LICENSE.txt) ／ [`ExGview/THIRD_PARTY_NOTICES.txt`](ExGview/THIRD_PARTY_NOTICES.txt)
