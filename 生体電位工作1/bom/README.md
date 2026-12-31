# 部品表（BOM）・調達ガイド・データシート一覧

『生体電位工作１』の題材基板 `cat_ears`（全 **23 品目・73 点**）を再現・調達するための部品表、一括注文コード、電極・スナップ調達情報、代替品指針、メーカー公式データシート URL をまとめています。

- **ダウンロード用 BOM CSV（UTF-8 BOM 付き）**: [`cat_ears_bom.csv`](cat_ears_bom.csv)
- **組み立て手順**: [`../docs/assembly_guide.md`](../docs/assembly_guide.md)
- **部品配置図（リファレンス番号対応）**: [`../hardware/docs/Parts_place.pdf`](../hardware/docs/Parts_place.pdf)
- **回路図・PCB データ**: [`../hardware/README.md`](../hardware/README.md)

> **注記**: メーカー配布のデータシート PDF 本体は著作権配慮のため本リポジトリには同梱せず、下記「5. 公式データシート URL 一覧」から直接取得できる形にしています。また価格・在庫・販売終了状況は 2026 年 12 月時点の確認値のため、発注前に各ショップの最新ページをご確認ください。
>
> **ステンシルについて**: ステンシルの頒布はありません。リフロー用の表面ステンシル専用ガーバーは [`../hardware/stencil/STENCIL-cat_ears-Top.zip`](../hardware/stencil/STENCIL-cat_ears-Top.zip) に用意しています。

---

## 1. 全 23 品目・73 点 部品表（カテゴリ別）

### 1-1. IC・モジュール・能動部品（5 品目 / 10 点）

| Ref | 数量 | 値・型番 | パッケージ | 調達先 / コード | 単価目安（税込） | コメント |
| --- | ---: | --- | --- | --- | ---: | --- |
| `IC1` | 1 | `AD8277BRZ-RL` | SOIC-14 | 秋月 [`116420`](https://akizukidenshi.com/catalog/g/g116420/) | ¥890 / 個 | 2ch 差動アンプ（**1 番ピン向き注意**） |
| `U1-U5` | 5 | `S-89713B-K8T2U` | TMSOP-8 (8-Pin SOP) | 秋月 [`114063`](https://akizukidenshi.com/catalog/g/g114063/) | ¥70 / 個 | 2 回路入 CMOS オペアンプ（**1 番ピン向き注意**） |
| `U6` | 1 | `XIAO-RP2350-DIP` | DIP モジュール | 秋月 [`129619`](https://akizukidenshi.com/catalog/g/g129619/) | ¥1,100 / 個 | Seeed XIAO RP2350（**USB-C 外向き注意**） |
| `U7,U8` | 2 | `TLP175A` | SOIC-4 (6-Pin SO4) | 秋月 [`116057`](https://akizukidenshi.com/catalog/g/g116057/) | ¥80 / 個 | フォトリレー 1a 接点 60V 0.1A（**1 番ピン向き注意**） |
| `U9` | 1 | `NR1640DC330AE1D` | SOT-23-5 | 秋月 [`117567`](https://akizukidenshi.com/catalog/g/g117567/) | ¥140 / 個 | 超低ノイズ 3.3V 200mA LDO（**向き注意**） |

### 1-2. コネクタ・端子台（2 品目 / 4 点）

| Ref | 数量 | 値・型番 | パッケージ | 調達先 / コード | 単価目安（税込） | コメント |
| --- | ---: | --- | --- | --- | ---: | --- |
| `J1,J2` | 2 | `XY308-2.54-3P` (`WJEK254-2.54-03P`) | 2.54mm 3P 緑 | 秋月 [`114218`](https://akizukidenshi.com/catalog/g/g114218/) | ¥30 / 個 | ターミナルブロック（**差し込み口外向き注意**） |
| `J3,J4` | 2 | `Conn_01x03_Pin` (L 型) | 2.54mm 1×3 L 型 | 秋月 [`101627`](https://akizukidenshi.com/catalog/g/g101627/) | ¥50 / 本 (40P) | 1×40P を 3P×2 本に分割使用 |

### 1-3. 抵抗（8 品目 / 36 点・すべて 1608 / 0603）

| Ref | 数量 | 抵抗値 | 推奨調達先 / コード | 千石販売単位目安 | 秋月コード（参考） | コメント |
| --- | ---: | --- | --- | ---: | --- | --- |
| `R17` | 1 | `10Ω` | 千石 [`EEHD-57F7`](https://www.sengoku.co.jp/mod/sgk_cart/detail.php?code=EEHD-57F7) | 10 個組 ¥53 | `113832`（5000 個リール） | 1/10W |
| `R34,R36-R38` | 4 | `100Ω` | 千石 [`EEHD-57FV`](https://www.sengoku.co.jp/mod/sgk_cart/detail.php?code=EEHD-57FV) | 10 個組 ¥53 | `130347`（100 個 ¥150） | 1/8W（RK73B） |
| `R1,R2,R23-R26` | 6 | `1kΩ` | 千石 [`EEHD-57GK`](https://www.sengoku.co.jp/mod/sgk_cart/detail.php?code=EEHD-57GK) | 10 個組 ¥53 | `130351`（100 個 ¥150） | 1/8W（RK73B） |
| `R18` | 1 | `2kΩ` | 千石 [`EEHD-0GXH`](https://www.sengoku.co.jp/mod/sgk_cart/detail.php?code=EEHD-0GXH) | 1 個 ¥53 | `116120`（5000 個リール） | ±0.1% 薄膜（通販専用取寄） |
| `R4,R5,R8,R9` | 4 | `3kΩ` | 千石 [`EEHD-0GXM`](https://www.sengoku.co.jp/mod/sgk_cart/detail.php?code=EEHD-0GXM) | 1 個 ¥53 | `106302`（2500 個リール） | ±0.1% 薄膜（通販専用取寄） |
| `R3,R6,R7,R10-R14,R19,R20,R22` | 11 | `10kΩ` | 千石 [`EEHD-57GX`](https://www.sengoku.co.jp/mod/sgk_cart/detail.php?code=EEHD-57GX) | 10 個組 ¥53 | `130355`（100 個 ¥150） | 1 枚で 2 組必要 |
| `R21,R27,R28,R33,R35` | 5 | `100kΩ` | 千石 [`EEHD-57HD`](https://www.sengoku.co.jp/mod/sgk_cart/detail.php?code=EEHD-57HD) | 10 個組 ¥53 | `130357`（100 個 ¥150） | 1/10W（RK73B） |
| `R29-R32` | 4 | `470kΩ` | 千石 [`EEHD-57HJ`](https://www.sengoku.co.jp/mod/sgk_cart/detail.php?code=EEHD-57HJ) | 10 個組 ¥53 | `106474`（2500 個リール） | 1/10W |

> ※ `R18`（2.0 kΩ）と `R4,R5,R8,R9`（3.0 kΩ）は千石電商の店頭常備 ±5% 品（E12 系列中心）にジャスト値がないため、通販では ±0.1% 薄膜精密抵抗を選定しています。ロット生産時は E24 1% チップ抵抗のまとめ買いで単価を大幅に下げられます。

### 1-4. コンデンサ（8 品目 / 23 点）

| Ref | 数量 | 定数・特性 | パッケージ | 調達先 / コード | 販売単位目安（税込） | コメント |
| --- | ---: | --- | --- | --- | ---: | --- |
| `C29,C30` | 2 | `470pF` 50V CH/C0G | 1608 (0603) | 千石 [`EEHD-6JPM`](https://www.sengoku.co.jp/mod/sgk_cart/detail.php?code=EEHD-6JPM) | 10 個組 ¥210 | 秋月 `109268` 販売終了のため代替（`GRM1882C1H471JA01D`） |
| `C28` | 1 | `10nF` (0.01μF 50V B) | 1608 (0603) | 秋月 [`113387`](https://akizukidenshi.com/catalog/g/g113387/) | 50 個パック ¥100 | 積層セラミック |
| `C1-C6` | 6 | `0.1μF` (100V X5R ※) | 1005 (0402) | 秋月 [`131687`](https://akizukidenshi.com/catalog/g/g131687/) | 50 個パック ¥100 | **1005 微小品・飛散注意**（BOM 表記差は下記 4 参照） |
| `C37` | 1 | `0.1μF` 100V X7R | 1608 (0603) | 秋月 [`114559`](https://akizukidenshi.com/catalog/g/g114559/) | 20 個パック ¥150 | 積層セラミック |
| `C20,C21,C35,C36` | 4 | `1μF` 25V B | 1608 (0603) | 秋月 [`130397`](https://akizukidenshi.com/catalog/g/g130397/) | 40 個パック ¥100 | 積層セラミック |
| `C31-C34` | 4 | `1μF` 25V PMLCAP | 3216 (1206) | 秋月 [`107397`](https://akizukidenshi.com/catalog/g/g107397/) | 1 個 ¥70 | 薄膜高分子積層（**熱負荷・吸湿注意**） |
| `C24-C27` | 4 | `10μF` 35V X5R | 1608 (0603) | 秋月 [`113161`](https://akizukidenshi.com/catalog/g/g113161/) | 10 個パック ¥150 | 積層セラミック |
| `C7` | 1 | `220μF` 6.3V | 7343 (EIA-W) | 秋月 [`117360`](https://akizukidenshi.com/catalog/g/g117360/) | 1 個 ¥120 | 導電性高分子アルミ電解（**有極性・逆実装厳禁**） |

---

## 2. 一括注文コピペ用リスト（秋月 14 品目 ＋ 千石 9 品目）

### 秋月電子通商 ブランケットオーダー（一括注文）

一括注文フォーム: https://akizukidenshi.com/catalog/quickorder/blanketorder.aspx

パック品の入り数を考慮した数量です（`1` 基板分: 概算 **¥3,750** ／ `2` 基板分: 概算 **¥6,850**、いずれも税込・送料別）。

**1 基板分**
```text
131687 1
117360 1
130397 1
113161 1
113387 1
107397 4
114559 1
116420 1
114218 2
101627 1
114063 5
129619 1
116057 2
117567 1
```

**2 基板分（予備・試作向け）**
```text
131687 1
117360 2
130397 1
113161 1
113387 1
107397 8
114559 1
116420 2
114218 4
101627 1
114063 10
129619 2
116057 4
117567 2
```

> ※ 1 個単位の SMD（`107397` PMLCAP、`114063` オペアンプ、`117567` LDO）は紛失・破損対策で +1〜2 個の予備追加をおすすめします。

### 千石電商 補完 9 品目（概算：1 基板分 ¥846 ／ 2 基板分 ¥1,217）

| Ref | 品目 | 1 基板分の注文数 | 2 基板分の注文数 | 管理コード |
| --- | --- | ---: | ---: | --- |
| `C29,C30` | 470pF 50V CH 1608 (10 個組) | 1 組 | 1 組 | [`EEHD-6JPM`](https://www.sengoku.co.jp/mod/sgk_cart/detail.php?code=EEHD-6JPM) |
| `R17` | 10Ω 1608 (10 個組) | 1 組 | 1 組 | [`EEHD-57F7`](https://www.sengoku.co.jp/mod/sgk_cart/detail.php?code=EEHD-57F7) |
| `R34,R36-R38` | 100Ω 1608 (10 個組) | 1 組 | 1 組 | [`EEHD-57FV`](https://www.sengoku.co.jp/mod/sgk_cart/detail.php?code=EEHD-57FV) |
| `R1,R2,R23-R26` | 1kΩ 1608 (10 個組) | 1 組 | 2 組 | [`EEHD-57GK`](https://www.sengoku.co.jp/mod/sgk_cart/detail.php?code=EEHD-57GK) |
| `R18` | 2.0kΩ ±0.1% 1608 (1 個) | 1 個 | 2 個 | [`EEHD-0GXH`](https://www.sengoku.co.jp/mod/sgk_cart/detail.php?code=EEHD-0GXH) |
| `R4,R5,R8,R9` | 3.0kΩ ±0.1% 1608 (1 個) | 4 個 | 8 個 | [`EEHD-0GXM`](https://www.sengoku.co.jp/mod/sgk_cart/detail.php?code=EEHD-0GXM) |
| `R3,R6,R7,R10-R14,R19,R20,R22` | 10kΩ 1608 (10 個組) | 2 組 | 3 組 | [`EEHD-57GX`](https://www.sengoku.co.jp/mod/sgk_cart/detail.php?code=EEHD-57GX) |
| `R21,R27,R28,R33,R35` | 100kΩ 1608 (10 個組) | 1 組 | 1 組 | [`EEHD-57HD`](https://www.sengoku.co.jp/mod/sgk_cart/detail.php?code=EEHD-57HD) |
| `R29-R32` | 470kΩ 1608 (10 個組) | 1 組 | 1 組 | [`EEHD-57HJ`](https://www.sengoku.co.jp/mod/sgk_cart/detail.php?code=EEHD-57HJ) |

---

## 3. 電極・電極スナップ調達ガイド（千石電商）

生体電位計測に必要なディスポ電極・スナップケーブルは、千石電商（秋葉原本店・せんごくネット通販）で手に入る SparkFun 製パーツが使えます（非医療・研究／教育／ホビー用途）。

| 種別 | 商品名 / 型番 | 価格目安（税込） | 特徴・選び方 |
| --- | --- | ---: | --- |
| **電極パッド** | SparkFun バイオメディカルセンサーパッド（10 個入）`SEN-12969` | ¥1,700（¥170/枚） | スナップ式使い捨てゲル電極。1ch＝3 枚、2ch 共通 `-`/`R`＝4 枚、2ch 独立＝6 枚使用 |
| **3 極スナップケーブル** | SparkFun センサーケーブル 電極パッド（3 コネクタ）`CAB-12970` | ¥1,800（¥600/極） | 末端が 3.5 mm 3 極プラグ。`J1`/`J2` に繋ぐ場合はプラグを切断して芯線を取り出す（極性は必ずテスタで導通確認） |
| **1 極スナップケーブル** | SparkFun MyoWare 2.0 Reference Cable `CAB-19244` | ¥250（¥250/極） | 1 極延長用。必要本数分だけ購入し、手元のツイストペア線や多芯シールド線へ繋ぐと**低コストかつ空間ノイズ低減に有利** |

### 概算コスト目安（生基板 ¥240 想定・税込・送料別）

| 構成 | 基板単体（生基板 ¥240 込） | ＋`SEN-12969` + `CAB-19244`×4 | ＋`SEN-12969` + `CAB-12970`×1 | ＋`SEN-12969` + `CAB-12970`×2 |
| --- | ---: | ---: | ---: | ---: |
| **純実装原価**（1 枚消費分按分） | 約 ¥3,910 | 約 ¥6,610 | 約 ¥7,410 | 約 ¥9,210 |
| **2 枚試作時**（1 枚あたり） | 約 ¥4,274 | 約 ¥6,974 | 約 ¥7,774 | 約 ¥9,574 |
| **1 枚新規買い切り**（最小販売単位） | 約 ¥4,836 | 約 ¥7,536 | 約 ¥8,336 | 約 ¥10,136 |

---

## 4. 表記差・注意点・代替品指針

- **`C1–C6` の定格・特性表記差**: KiCad BOM 上は `0.1μF50V X7R` ですが、秋月 `131687` の実商品は **`0.1μF 100V X5R 1005`（`GRM155R62A104KE14D`）** です。デカップリング用途で耐圧にも余裕があるため、そのまま実装して問題ありません。
- **`C29, C30`（`470pF`）の終売代替**: 秋月 `109268` は販売終了です。千石 `EEHD-6JPM` など、容量変動の小さい **CH / C0G 特性（50V 以上・1608）** を選んでください。
- **`C31–C34`（`PMLCAP` 1 μF 25V 3216）**: 代替時は同サイズのフィルムコンデンサ（やむを得ない場合は高耐圧低歪み MLCC 25–50V）を推奨します。吸湿品の加熱は破損の恐れがあるため防湿保管してください。
- **`C7`（`220μF 6.3V`）**: 導電性高分子アルミ電解コンデンサのため**有極性**です。基板シルクの `+` と部品マークを必ず合わせてください（6.3V 以上 100–220 μF タンタル等でも代替可）。
- **`J3, J4`（L 型ピンヘッダ）**: 秋月 `101627`（1×40P）をニッパーで 3P ずつ 2 本に切り出して使います。
- **`U6`（`XIAO-RP2350-DIP`）**: 直付けまたは `2.54 mm` 7P ピンソケット×2 のどちらでも実装可能です。ファームウェアは RP2350 デュアルコア＋ADC を前提としているため、`XIAO-RP2350` の使用を推奨します。
- **`U1–U5`（`S-89713B-K8T2U`）**: 代替時は 3.3V 単電源 Rail-to-Rail・低バイアス電流の CMOS 2 回路入オペアンプ（TMSOP-8 互換）を選定してください。
- **`U7, U8`（`TLP175A`）**: 必ず **ノーマリーオープン（1a 接点）** 品を選んでください（b 接点品では制御論理が逆転します）。

---

## 5. 公式データシート URL 一覧

| Ref | 部品・型番 | 公式データシート PDF URL |
| --- | --- | --- |
| `IC1` | `AD8277BRZ-RL` | https://akizukidenshi.com/goodsaffix/AD8277.pdf |
| `U1-U5` | `S-89713B-K8T2U` | https://akizukidenshi.com/goodsaffix/S89713_J.pdf |
| `U6` | `RP2350`（マイコン） | https://datasheets.raspberrypi.com/rp2350/rp2350-datasheet.pdf |
| `U6` | `Seeed XIAO RP2350 v1.0`（回路図） | https://files.seeedstudio.com/wiki/XIAO-RP2350/res/Seeed-Studio-XIAO-RP2350-v1.0.pdf |
| `U7,U8` | `TLP175A` | https://akizukidenshi.com/goodsaffix/tlp175a.pdf |
| `U9` | `NR1640DC330AE1D` | https://akizukidenshi.com/goodsaffix/nr1640.pdf |
| `J1,J2` | `WJEK254-2.54-XXP-1YY-00A` | https://akizukidenshi.com/goodsaffix/WJEK254-2.54-XXP-1YY-00A.pdf |
| `J3,J4` | `PH-1X__RG(2)` | https://akizukidenshi.com/goodsaffix/PH-1X__RG(2)_2021.pdf |
| `R1,R2,R23-R26,R3,R6,R7,R10-R14,R19-R22,R27,R28,R33-R38` | `KOA RK73B` | https://akizukidenshi.com/goodsaffix/rk73b.pdf |
| `R4,R5,R8,R9,R17,R18,R29-R32` | `RC` シリーズ | https://akizukidenshi.com/goodsaffix/rc.pdf |
| `C1-C6` | `GRM155R62A104KE14D` | https://akizukidenshi.com/goodsaffix/GRM155R62A104KE14D.pdf |
| `C7` | `ECASD40J227M010KA0` | https://akizukidenshi.com/goodsaffix/ECASD40J227M010KA0.pdf |
| `C20,C21,C35,C36` | `GRM188B31E105KA75` | https://akizukidenshi.com/goodsaffix/GRM188B31E105KA75.pdf |
| `C24-C27` | `GRM188R6YA106MA73` | https://akizukidenshi.com/goodsaffix/GRM188R6YA106MA73.pdf |
| `C28` | `GRM188B11H103KA01` | https://akizukidenshi.com/goodsaffix/GRM188B11H103KA01.pdf |
| `C29,C30` | 村田コンデンサ品番資料 | https://akizukidenshi.com/goodsaffix/murata_cap_hinban.pdf |
| `C31-C34` | `PMLCAP MU` シリーズ | https://akizukidenshi.com/goodsaffix/mu_series.pdf |
| `C37` | `GRM188R72A104KA35D` | https://akizukidenshi.com/goodsaffix/GRM188R72A104KA35.pdf |
