# ハードウェア資料（`cat_ears` 2ch 生体電位計測基板）

『生体電位工作１』で製作・検証した 2ch 生体電位計測基板 **`cat_ears`** の回路図 PDF・部品配置図 PDF・基板アートワーク PDF・**表面メタルマスク（ステンシル）発注専用ガーバー** を公開しています。

- 部品表・調達コード・代替品指針: [`../bom/README.md`](../bom/README.md)
- 組み立て手順: [`../docs/assembly_guide.md`](../docs/assembly_guide.md)
- ファームウェア仕様: [`../../ExGview/FIRMWARE_USAGE.md`](../../ExGview/FIRMWARE_USAGE.md)
- 計測結果・高解像度カラー画像集: [`../measurements/README.md`](../measurements/README.md)

---

## 1. 基板仕様サマリ

| 項目 | 仕様 |
| --- | --- |
| **基板サイズ / 層数** | `50.0 × 30.0 mm` / **2 層**（表面 SMD 実装・裏面スルーホール実装） |
| **入力チャネル** | 2ch 独立差動（`J1` / `J2` ターミナルブロック `- / R / +`）＋ アクティブ DRL |
| **総合アナログゲイン** | `433.33 V/V`（`(13/3) × 1 × 100`、52.74 dB） |
| **電源 / 基準電位** | USB `VBUS` → 低ノイズ LDO `NR1640DC330AE1D` による `+3.3VA` 単電源、`GNDREF = 1.650 V` |
| **DC オフセット除去** | `U2A/U5B` + `PMLCAP`（1 μF 25V）による DC サーボ ＋ `TLP175A` 高速セトリング切替 |
| **部品構成** | 全 **23 品目・73 点**（`IC1`: `AD8277BRZ-RL`、`U1–U5`: `S-89713B-K8T2U`、`U6`: `XIAO-RP2350-DIP`、`U7/U8`: `TLP175A`、`U9`: `NR1640DC330AE1D`） |

### Seeed XIAO RP2350（`U6`）ピン配置

| XIAO ピン | GPIO / 機能 | 接続先・役割 |
| --- | --- | --- |
| `D0` | `GPIO26` (ADC0) | CH1 アナログ信号入力 |
| `D1` | `GPIO27` (ADC1) | CH2 アナログ信号入力 |
| `D8` | `GPIO2` | CH1 `TLP175A`（`U7`）制御（`HIGH`=通常計測 / `LOW`=高速セトリング） |
| `D9` | `GPIO4` | CH2 `TLP175A`（`U8`）制御（`HIGH`=通常計測 / `LOW`=高速セトリング） |
| `D7` | `GPIO1` | 補助デジタル出力（`J4` 側・現行 FW では LOW 固定） |
| `D10` | `GPIO3` | 補助デジタル出力（`J3` 側・現行 FW では LOW 固定） |

---

## 2. 収録ファイル一覧

| パス | 内容 |
| --- | --- |
| [`docs/circuit.pdf`](docs/circuit.pdf) | 最終版回路図（ベクタ PDF） |
| [`docs/Parts_place.pdf`](docs/Parts_place.pdf) | 部品配置図（全リファレンス番号 `R1–R38` / `C1–C37` / `U1–U9` / `IC1`・1 番ピン向き確認用・ベクタ PDF） |
| [`docs/ArtWork.pdf`](docs/ArtWork.pdf) | 最終版基板アートワーク・パッド・シルク確認図（ベクタ PDF） |
| [`stencil/STENCIL-cat_ears-Top.zip`](stencil/STENCIL-cat_ears-Top.zip) | **表面ステンシル発注専用ガーバー**（`cat_ears-PasteTop.gbr` ＋ `cat_ears-EdgeCuts.gbr` の 2 点のみ収録） |

> **1 番ピンの見分け方**: `IC1`・`U1–U5` などの IC は、**シルクの枠線がパッドの横まで飛び出ている箇所が 1 番ピン**です（`U7` / `U8` / `U9` には三角マーク `▶` / `◀` / `▲` も併記されています）。

---

## 3. 表面ステンシル（メタルマスク）発注ガイド

ステンシルの頒布はありません。`cat_ears` は SMD 部品をすべて表面（Top）に集めているため、リフロー実装される方は表面ステンシル（**Top 片面のみ**）を [`stencil/STENCIL-cat_ears-Top.zip`](stencil/STENCIL-cat_ears-Top.zip) から各自ご発注ください。基板メーカー（JLCPCB 等）の **SMT Stencil** 注文画面へそのままアップロードできます。

- **収録レイヤ**: `cat_ears-PasteTop.gbr`（表面クリームはんだ開口）＋ `cat_ears-EdgeCuts.gbr`（外形 `50 × 30 mm`）の **2 ファイルのみ**
- **Stencil Side**: `Top`（片面のみ）
- **Stencil Type**: フレームなし（`Framework: No` / Custom Size 等）で十分使えます
- **Electropolishing（電解研磨）**: 予算に余裕があれば追加すると、`1005`（`C1–C6`）などの微小パッドでクリームはんだの離れがさらに良くなります
- **印刷時のジグ**: 同じ厚みの予備基板を本番基板の周囲に並べてマスキングテープで固定すると、フレームなしでも水平に安定します（詳細は [`../docs/assembly_guide.md`](../docs/assembly_guide.md)）
