# 『生体電位工作１』補足データ・資料一式

技術同人誌『生体電位工作１』（迅生出版／電迅、2026 年 12 月 30 日 C109 頒布予定、B5・82 ページ）の本誌に収まりきらなかった組み立てガイド・BOM・動作確認／FAQ・ステンシル用ガーバー・本誌収録の計測結果高解像度カラー画像を公開しています。

> **重要（非医療機器）**: 本資料および関連ハードウェア（`cat_ears`）・ソフトウェア（`ExGView`）は**研究・教育・趣味目的の電子工作**です。医療上の診断・治療・健康判断には使用できません。人体へ電極を装着する際は、必ず **バッテリー駆動 PC 等の商用電源から絶縁された環境** を使用し、USB 抜き差し・FW 書込前には電極をすべて取り外してください。

---

## ディレクトリ構成と詳細ガイド

| ディレクトリ | 内容 | 詳細 Markdown |
| --- | --- | --- |
| [`docs/`](docs/) | 組み立てガイド（第 13 章相当）・動作確認・トラブルシューティング・FAQ（第 14 章相当）・解説画像 | [`docs/README.md`](docs/README.md) / [`assembly_guide.md`](docs/assembly_guide.md) / [`bringup_and_faq.md`](docs/bringup_and_faq.md) |
| [`bom/`](bom/) | 全 23 品目・73 点 BOM、秋月一括注文コード、千石補完・電極/スナップ調達情報、代替品指針、公式データシート URL | [`bom/README.md`](bom/README.md)（CSV: [`bom/cat_ears_bom.csv`](bom/cat_ears_bom.csv)） |
| [`hardware/`](hardware/) | `cat_ears` 基板仕様、回路図/部品配置図/アートワーク PDF、**表面ステンシル専用ガーバー**（ステンシルの頒布なし） | [`hardware/README.md`](hardware/README.md) |
| [`measurements/`](measurements/) | 本誌 B5 モノクロ紙面で潰れやすい **計測結果グラフ全 19 点の高解像度カラー原本** | [`measurements/README.md`](measurements/README.md) |

> **ソフトウェア・ファームウェア**: Windows 計測アプリ `ExGView.exe`・CLI 書込ツール `cat_ears_flasher.exe`・Seeed XIAO RP2350 ファームウェア（`cat_ears_eeg.ino` / `.uf2`）は [`../ExGview/`](../ExGview/) にまとめて収録しています（[`USAGE.md`](../ExGview/USAGE.md) ／ [`FIRMWARE_USAGE.md`](../ExGview/FIRMWARE_USAGE.md)）。

---

## 目的別スタートガイド

- **部品を揃えて組み立てたい**: [`bom/README.md`](bom/README.md) → [`docs/assembly_guide.md`](docs/assembly_guide.md)（[`hardware/docs/Parts_place.pdf`](hardware/docs/Parts_place.pdf) と [`hardware/docs/ArtWork.pdf`](hardware/docs/ArtWork.pdf) を横に開いて作業）
- **表面ステンシルを発注したい**: [`hardware/README.md`](hardware/README.md#3-表面ステンシルメタルマスク発注ガイド)
- **基板をすぐ動かしたい**: [`../ExGview/USAGE.md`](../ExGview/USAGE.md) → [`docs/bringup_and_faq.md`](docs/bringup_and_faq.md)
- **本誌の計測結果を高解像度カラーで見たい**: [`measurements/README.md`](measurements/README.md)
- **ノイズや飽和が解決しない**: [`docs/bringup_and_faq.md`](docs/bringup_and_faq.md#2-トラブルシューティング動かないときに見る順番)
- **ファームウェアを再ビルドしたい**: [`../ExGview/FIRMWARE_USAGE.md`](../ExGview/FIRMWARE_USAGE.md#6-arduino-ide-からの再ビルド差し替えlgpl-21-対応)

---

## 関連リンク

- 配布ソフトウェア `ExGView`: [`../ExGview/README.md`](../ExGview/README.md)
- リポジトリトップ: [`../README.md`](../README.md)
