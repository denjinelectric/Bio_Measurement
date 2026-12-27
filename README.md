# Bio_Measurement

サークル **迅生出版**（電迅 / `@denjin_electric`）が制作する生体電位計測関連の同人誌・ハードウェア・ファームウェア・計測ソフトウェアを公開するリポジトリです。

現在は技術同人誌 **『生体電位工作１』**（2026-12-30 C109 頒布予定・B5 82P）の本誌で紙幅や更新性の都合から Web 公開とした **組み立てガイド・動作確認／FAQ・BOM／調達情報・KiCad／ガーバー・LTspice・ファームウェア・Windows ネイティブ計測アプリ `ExGView`** を収録しています。

> **安全上のご注意（非医療用途）**: 本リポジトリのハードウェア・ファームウェア・ソフトウェアはすべて **研究・教育・趣味目的の電子工作ツール** です。医療上の診断・治療には使用できません。人体へ電極を装着する際は、必ず **バッテリー駆動 PC 等の商用電源から絶縁された環境** をご使用ください。

---

## ディレクトリ構成と詳細ガイド一覧

各ディレクトリに詳細な解説 Markdown と関連データを格納しています。

| ディレクトリ | 解説 | 詳細 Markdown |
| --- | --- | --- |
| [`ExGview/`](ExGview/) | Windows 向けネイティブ計測・解析アプリ **`ExGView.exe`**、CLI 書込ツール **`cat_ears_flasher.exe`**、RP2350 ファームウェア（`cat_ears_eeg.ino` / `.uf2`）、ライセンス・帰属表示 | [`ExGview/README.md`](ExGview/README.md) ／ [`USAGE.md`](ExGview/USAGE.md) ／ [`FIRMWARE_USAGE.md`](ExGview/FIRMWARE_USAGE.md) |
| [`生体電位工作1/`](生体電位工作1/) | 『生体電位工作１』補足データ一式の総合目次・目的別スタートガイド | [`生体電位工作1/README.md`](生体電位工作1/README.md) |
| └ [`生体電位工作1/docs/`](生体電位工作1/docs/) | 本誌未収録の組み立て手順（第 13 章相当）・動作確認／トラブルシューティング／FAQ（第 14 章相当）・解説画像 | [`docs/README.md`](生体電位工作1/docs/README.md) ／ [`assembly_guide.md`](生体電位工作1/docs/assembly_guide.md) ／ [`bringup_and_faq.md`](生体電位工作1/docs/bringup_and_faq.md) |
| └ [`生体電位工作1/bom/`](生体電位工作1/bom/) | 全 23 品目・73 点 BOM、秋月一括注文コード、千石補完・電極/スナップ調達ガイド、代替品指針、公式データシート URL | [`bom/README.md`](生体電位工作1/bom/README.md)（CSV: [`cat_ears_bom.csv`](生体電位工作1/bom/cat_ears_bom.csv)） |
| └ [`生体電位工作1/hardware/`](生体電位工作1/hardware/) | `cat_ears` 基板仕様、回路図/アートワーク PDF、**表面ステンシル専用ガーバー**（ステンシルの頒布なし） | [`hardware/README.md`](生体電位工作1/hardware/README.md) |
| └ [`生体電位工作1/measurements/`](生体電位工作1/measurements/) | 本誌収録の **計測結果グラフ全 19 点（高解像度カラー PNG）** — 紙面で潰れた細部を拡大閲覧可能 | [`measurements/README.md`](生体電位工作1/measurements/README.md) |

---

## 目的別クイックリンク

- **ソフトをダウンロードして使う（デモモードあり）**: [`ExGview/ExGView.exe`](ExGview/ExGView.exe) ／ [`ExGview/USAGE.md`](ExGview/USAGE.md)
- **部品を揃えて表面ステンシルを発注する**: [`生体電位工作1/bom/README.md`](生体電位工作1/bom/README.md) ／ [`STENCIL-cat_ears-Top.zip`](生体電位工作1/hardware/stencil/STENCIL-cat_ears-Top.zip)
- **キットを組み立てる**: [`生体電位工作1/docs/assembly_guide.md`](生体電位工作1/docs/assembly_guide.md) ／ [`ArtWork.pdf`](生体電位工作1/hardware/docs/ArtWork.pdf)
- **動作確認・ノイズや飽和の切り分け**: [`生体電位工作1/docs/bringup_and_faq.md`](生体電位工作1/docs/bringup_and_faq.md)
- **本誌の計測結果を高解像度カラーで見る**: [`生体電位工作1/measurements/README.md`](生体電位工作1/measurements/README.md)
- **ファームウェアを書く・改造する**: [`ExGview/FIRMWARE_USAGE.md`](ExGview/FIRMWARE_USAGE.md)

---

## 関連リンク・ライセンス

- **サークル / 著者**: 迅生出版 ／ 電迅（X: [`@denjin_electric`](https://x.com/denjin_electric)）
- **頒布・BOOTH**: https://denjin.booth.pm/
- **リポジトリ全体ライセンス**: [`LICENSE`](LICENSE)（MIT License）
- **ExGView ライセンス・帰属表示**: [`ExGview/LICENSE.txt`](ExGview/LICENSE.txt) ／ [`ExGview/THIRD_PARTY_NOTICES.txt`](ExGview/THIRD_PARTY_NOTICES.txt)
