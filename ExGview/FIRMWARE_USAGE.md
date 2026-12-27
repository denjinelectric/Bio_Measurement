# `cat_ears_eeg` ファームウェア 使い方ガイド（Seeed XIAO RP2350）

『生体電位工作１』向け生体電位計測基板（`cat_ears` / Seeed XIAO RP2350）用ファームウェアと書き込み手順をまとめています。

---

## 1. 収録ファイル

| ファイル | 内容 | ライセンス |
|---|---|---|
| `cat_ears_eeg.ino` | Arduino スケッチ正本（Seeed XIAO RP2350 用） | MIT License |
| `cat_ears_eeg.ino.uf2` | コンパイル済みファームウェア（RP2350-E10 エラッタ対応マルチストリーム UF2） | MIT + `arduino-pico` (LGPL-2.1-or-later) / `pico-sdk` (BSD-3-Clause) / `TinyUSB` (MIT) |
| `FIRMWARE_USAGE.md` | 本ドキュメント | — |

---

## 2. 安全上の注意

> **必ず守ってください**: ファームウェアの書き込み前および USB ケーブルの抜き差し前には、**人体からすべての電極を取り外してください**。本ハードウェア・ファームウェアは研究・教育・趣味目的の非医療機器です。

---

## 3. ハードウェアピン配置（Seeed XIAO RP2350 / `cat_ears` 基板）

| ピン | GPIO / 機能 | 用途 |
|---|---|---|
| `D0` | `GPIO26` (ADC0) | CH1 アナログ入力 |
| `D1` | `GPIO27` (ADC1) | CH2 アナログ入力 |
| `D8` | `GPIO2` | CH1 DC サーボ高速セトリング切替（TLP175A：`HIGH`=通常計測 / `LOW`=高速セトリング） |
| `D9` | `GPIO4` | CH2 DC サーボ高速セトリング切替（TLP175A：`HIGH`=通常計測 / `LOW`=高速セトリング） |
| `D7` | `GPIO1` | 補助デジタル出力（LOW 固定） |
| `D10` | `GPIO3` | 補助デジタル出力（LOW 固定） |
| `LED_BUILTIN` | `GPIO25` | 状態 LED（active-LOW） |

- AFE 基準・ゲイン定数: `VREF = 3.300 V`、`GNDREF = 1.650 V`、`AFE_GAIN = (13/3) × 100 ≈ 433.33 V/V`

---

## 4. 書き込み方法（3通り）

### 方法 A: `ExGView.exe` から書き込む（推奨・GUI）
1. 電極を人体から外した状態で XIAO RP2350 を USB 接続します。
2. `ExGView.exe`（[ExGView 使い方ガイド](USAGE.md)）右上の **`FW書込`** を開き、安全チェックリストを確認します。
3. 内蔵 UF2（または本フォルダの `cat_ears_eeg.ino.uf2` を外部選択）で書き込みを実行します。

### 方法 B: `cat_ears_flasher.exe` から書き込む（CLI）
`cat_ears_flasher.exe` を使うとコマンドラインから書き込み・情報確認ができます。

```powershell
# 内蔵 UF2 のサイズ・ブロック数・Family ID・SHA-256 を確認
.\cat_ears_flasher.exe --info --no-pause

# 検出中の RP2350 ドライブと COM ポート一覧を表示
.\cat_ears_flasher.exe --list --no-pause

# 指定 COM ポートへ 1200bps リセット信号を送って内蔵 UF2 を書込
.\cat_ears_flasher.exe --port COM5

# 指定 BOOTSEL ドライブへ直接書込
.\cat_ears_flasher.exe --drive E:\

# 外部 / 自作ビルドの .uf2 を指定して書込
.\cat_ears_flasher.exe --uf2 path\to\cat_ears_eeg.ino.uf2
```

### 方法 C: 手動 BOOTSEL 書き込み
1. 電極を人体から外します。
2. XIAO RP2350 上の **`B`（BOOT）ボタン** を押しながら USB ケーブルを PC へ接続します。
3. PC に `RP2350` ドライブが表示されたら、`cat_ears_eeg.ino.uf2` をドラッグ＆ドロップします（書き込み完了後、自動で再起動します）。

---

## 5. シリアルコマンド一覧（USB CDC / 115200 bps）

コマンドは改行（`\n` または `\r`）区切りで送信します。

| コマンド | 動作 |
|---|---|
| `I` | デバイス情報・現在状態を取得 |
| `R250` / `R500` / `R1000` | サンプリング周波数を 250 / 500 / 1000 Hz に変更 |
| `O1` / `O32` | オーバーサンプリング回数設定（`DB` バーストモード時） |
| `D0` / `D1` / `D2` / `DB` | デシメーションモード切替（`D0`: 2ch 通常 / `D1`: CH1 500k / `D2`: CH2 500k / `DB`: バースト） |
| `S` / `S1` / `S2` | 500 ms 高速セトリングパルス実行（両ch / CH1 / CH2） |
| `H1` / `H0` | セトリング HOLD 両ch ON / OFF |
| `H11` / `H10` | セトリング HOLD CH1 ON / OFF |
| `H21` / `H20` | セトリング HOLD CH2 ON / OFF |
| `A1` / `A0` | マイコン側自動飽和復帰 ON / OFF（既定: OFF、飽和継続 1500 ms で発火） |
| `M1` / `M0` | テスト波形モード ON / OFF |
| `P1` / `P0` | プロッタ出力モード ON / OFF |
| `L0` / `L1` / `L2` | オンボード LED モード（`L0`: 消灯 / `L1`: 微灯 / `L2`: 点滅） |
| `C1,<ksps>` / `C2,<ksps>` | 高速ワンショット捕捉（4096 サンプル、`20` / `100` / `500` ksps 等） |

---

## 6. Arduino IDE からの再ビルド・差し替え（LGPL-2.1 対応）

`cat_ears_eeg.ino.uf2` は **`earlephilhower/arduino-pico`** コア（**LGPL-2.1-or-later**、https://github.com/earlephilhower/arduino-pico ）を静的リンクしてビルドされています。

ユーザーは Arduino IDE 等で以下の構成から `cat_ears_eeg.ino` を再コンパイル（`arduino-pico` を改変したビルドを含む）し、生成した `.uf2` を `ExGView`（`FW書込` → 外部 `.uf2` 選択）、`cat_ears_flasher.exe --uf2 <path>`、または手動 BOOTSEL で XIAO RP2350 へ自由に差し替えることができます。

1. Arduino IDE のボードマネージャで **`Raspberry Pi Pico/RP2040/RP2350` (`earlephilhower/arduino-pico`)** をインストール
2. ボードに **`Seeed XIAO RP2350`** を選択
3. `cat_ears_eeg.ino` を開き、**コンパイル済みバイナリを出力**して生成された `.uf2` を使用
