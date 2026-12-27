# ExGview（ExGView 実行ファイル・使い方・ライセンス）

自作生体電位計測基板（`cat_ears` / Seeed XIAO RP2350）および将来の多チャネル構成（8ch〜32ch / LSL ストリーム）に対応した、Windows 向けネイティブ生体電位計測・解析ツール **`ExGView`** の配布ディレクトリです。

- **詳細な使い方・機能・安全注意事項・ショートカット・ベンチマーク**: [**`USAGE.md`**](USAGE.md)
- **ファームウェア詳細（ピン配置・書込手順・シリアルコマンド・再ビルド）**: [**`FIRMWARE_USAGE.md`**](FIRMWARE_USAGE.md)

## 収録ファイル

| ファイル | 内容 |
| --- | --- |
| [`ExGView.exe`](ExGView.exe) | ネイティブ GUI アプリ本体（ダーク/ライト両対応・RP2350 ファームウェア内蔵・LSL 対応） |
| [`cat_ears_flasher.exe`](cat_ears_flasher.exe) | 単体動作する RP2350 ファームウェア書込 CLI ツール（UF2 バイナリ内蔵） |
| [`cat_ears_eeg.ino`](cat_ears_eeg.ino) | Seeed XIAO RP2350 用 Arduino スケッチ正本（MIT License） |
| [`cat_ears_eeg.ino.uf2`](cat_ears_eeg.ino.uf2) | コンパイル済み UF2 バイナリ（RP2350-E10 エラッタ対応） |
| [`USAGE.md`](USAGE.md) | 詳細マニュアル（初回 SmartScreen 対処・デモモード・5 画面・`DSP ▾`・録画形式・動作環境） |
| [`FIRMWARE_USAGE.md`](FIRMWARE_USAGE.md) | ファームウェア詳細ガイド（ピン配置・3 通りの書込手順・コマンド一覧・LGPL-2.1 再ビルド手順） |
| [`LICENSE.txt`](LICENSE.txt) | 本ソフトウェアのライセンス全文（MIT License） |
| [`THIRD_PARTY_NOTICES.txt`](THIRD_PARTY_NOTICES.txt) | 同梱ライブラリ・フォント・内蔵ファームウェアの帰属表示（`serialport` / `liblsl` / `arduino-pico` 等） |

## 関連リンク

- ファームウェア・ピン配置・再ビルド手順: [`FIRMWARE_USAGE.md`](FIRMWARE_USAGE.md)
- 『生体電位工作１』動作確認・トラブルシューティング: [`../生体電位工作1/docs/bringup_and_faq.md`](../生体電位工作1/docs/bringup_and_faq.md)
- リポジトリトップ: [`../README.md`](../README.md)
