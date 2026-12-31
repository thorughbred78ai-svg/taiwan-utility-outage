# API 文件 / API Reference — taiwan-utility-outage

台灣停水停電查詢平台 / Taiwan Utility Outage Platform · Creator: HHHuang · MIT
Base URL: `http://127.0.0.1:8920`（僅綁本機、無金鑰、全部唯讀）

資料來源（2026-12-25 實測）：台水停水資訊開放資料（data.gov.tw 6050，9 筆進行中）、北水處停水資訊開放資料（128236，28 筆）、台電 24 區營業處計畫性工作停電公開公告（解析去重 3,290 筆）。台電突發停電查詢需地址／電號＋驗證碼，未串接。快取 30 分鐘；來源抓取失敗保留舊資料並標 `stale`／`error`。

## 共通篩選參數 / Common filter parameters

`/api/outages`、`/api/outages.geojson`、`/api/export/outages.csv` 共用：

| 參數 | 說明 | 預設 |
|---|---|---|
| `kind` | `water`（停水／降壓）或 `power`（計畫性停電） | 全部 |
| `provider` | `taiwater`／`taipei_water`／`taipower` | 全部 |
| `county` | 縣市名（台／臺自動正規化，如 `桃園市`） | 全部 |
| `district` | 行政區名（比對行政區欄位與範圍文字） | 全部 |
| `q` | 關鍵字（縣市／行政區／範圍／原因／單位／編號） | 無 |
| `status` | `ongoing`／`upcoming`／`ended`／`unknown` | 全部 |
| `days` | 未來天數窗（0＝全部，上限 365；已結束逾 1 天者排除） | 14 |
| `limit` | 回傳上限（1–5000；GeoJSON/CSV 未指定時 5000） | 200 |

## 公告物件 / Outage object

```json
{
  "id": "taipower-d103-20261228-H25137-xxxxxxxx",
  "kind": "power",
  "subtype": "outage",
  "provider": "taipower",
  "provider_name": "台灣電力公司",
  "unit": "桃園區處",
  "county": "桃園市",
  "district": "八德區",
  "area": "桃園市八德區友聯街52號…",
  "reason": "新增設線路施工",
  "category": "計畫性工作停電",
  "start": "2026-12-28 00:00",
  "end": "2026-12-28 03:00",
  "date_text": "2026-12-28",
  "time_text": "自 0 時 0 分至 3 時 0 分",
  "daily_window": false,
  "households": null,
  "contact": "1911",
  "url": "https://service.taipower.com.tw/branch/d103/xcnotice?xsmsid=…",
  "lat": 24.99,
  "lon": 121.30,
  "geo_precision": "county_center_approx",
  "status": "upcoming"
}
```

- `subtype`：`outage`（停水／停電）、`low_pressure`（降壓）、`outage_and_low_pressure`（停水＋降壓）。
- `start`／`end` 為臺北時間 `YYYY-MM-DD HH:MM`；北水處多日案件 `daily_window=true`，表示期間內每日 `time_text` 時段停水，`date_text` 為上游民國日期原文。
- `households` 僅台水提供（影響戶數），其餘為 `null`。
- 北水處 `reason` 為空字串：上游開放資料無原因欄位，請用 `url` 官方連結。
- `lat`／`lon` 為縣市中心近似標記（`geo_precision=county_center_approx`），**非實際影響範圍**；無縣市可判讀時為 `null`／`none`。
- `status` 依伺服器時間即時計算；多日每日時段案件在當日時段外標 `upcoming`。

## 端點 / Endpoints

### GET `/`
雙語儀表板 HTML（GIS 圖台、地址查詢、清單、詳情、聯絡資訊、來源）。

### GET `/api/health`
```json
{ "status": "ok", "service": "taiwan-utility-outage", "version": "1.0.0" }
```

### GET `/api/sources`
來源狀態清單：`id`、`name_zh/name_en`、`connected`、`status`（`ok`／`stale`／`error`／`not_connected`）、`count`、`fetched_at`、`note_zh/note_en`、`official_url`、`dataset_url`，及 `cache_ttl_secs`（1800）。台電突發停電來源 `connected=false`、`status=not_connected`。

### GET `/api/dashboard?days=14`
彙總：`generated_at`、`days`、`total`、`water`、`power`、`ongoing`、`upcoming`、`starting_next_24h`、`counties_affected`、`by_county[]`（縣市與筆數，降冪）、`by_provider`、`sources[]`、`disclaimer_zh/en`。

### GET `/api/outages?...`
公告清單，進行中優先、其次即將開始、已結束最後，同組依開始時間排序。
回傳 `generated_at`、`total`（篩選後總數）、`returned`、`outages[]`。

### GET `/api/outages.geojson?...`
GeoJSON `FeatureCollection`，每筆為 Point（縣市中心近似），`properties` 為完整公告物件；頂層 `geo_precision_note` 說明精度限制。無座標者不列入。

### GET `/api/outages/{id}`
單筆公告物件；不存在回 404 `{ "error": "outage not found" }`。

### GET `/api/address-check?q=桃園市八德區友聯街&days=14`
地址／路名文字比對。`q` 必填且至少 2 字，否則 400。
回傳 `query`、`interpreted{county,district,keyword}`、`total_matches`、`matches[]`（公告物件加 `match_score`，上限 50）、`warning_zh/en`（查無符合不代表沒有停水／停電）、`official_guidance[]`（台水／北水處／台電官方查詢連結與客服電話）。
查詢含路名時須路名本身符合（僅同行政區不列入，避免誤導）；無路名時以行政區層級比對；僅縣市相同不列入。

### GET `/api/contacts`
官方聯絡資訊（2026-12-25 核對）：`verified_at`、`contacts[]`（`provider`、`name_zh/name_en`、`hotline`、`note_zh/note_en`、`url`）。台水 1910、北水處 (02)8733-5678、台電 1911。

### GET `/api/export/outages.csv?...`
CSV 匯出（UTF-8，公式注入防護）：`id,kind,subtype,provider,unit,county,district,status,start,end,category,reason,area,households,contact,url`。

## 錯誤 / Errors

- 400：`address-check` 的 `q` 缺失或少於 2 字。
- 404：公告 id 不存在。
- 上游抓取失敗不回 5xx：`/api/sources` 與 dashboard 的 `sources` 標 `stale`／`error` 並附說明，公告清單保留舊資料（首次即失敗則該來源為空，**不代表無停水停電**）。

## 限制 / Limitations

非官方發布；台水開放資料未含未來預定停水；北水處無原因欄位；台電僅計畫性工作停電，突發停電未串接；地圖標記為縣市中心近似；地址查詢為文字比對。詳見 README「限制」。

## 日夜主題／六語／本機 AI（批次 B）/ Theme, six languages, local AI

- Primer+Linear 日間／夜間切換（hh-theme-v1，附加 CSS/JS，不改原操作；地圖圖磚/canvas/狀態色維持原色，深色非全頁）。
- 六語 UI（繁中/English/日本語/한국어/Français/Deutsch，`?lang=ja|ko|fr|de`）：部分翻譯，僅主要文案，未譯處維持繁中/英文並於 UI 標示。
- 本機 AI：摘要/分類/問答/異常偵測/報告草稿，Ollama qwen 優先、信心<0.80或複雜才升級雲端（機密永不升級、無雲端金鑰 cannot_judge、高風險人工確認、負載與 90°C 溫度降載/延後、啟停閘門）。詳見 [docs/AI.md](docs/AI.md)。
- 證據：`GET /api/evidence`，未記錄逐筆來源為 cannot_judge，不代表安全。PMTiles：`GET /api/pmtiles` 目前 cannot_judge（writer 已納入、collection 未接線，絕不回空檔）。
- 離線行為見上方離線小節；主題/六語/AI 卡為本機附加資源，AI 推論需本機 Ollama，雲端升級需操作者自備金鑰（mode 600，勿入 repo）。
- 截圖缺口：`docs/screenshot.png` 為改版前畫面（未含日夜切換與 AI 卡），待實機重拍，未偽造新圖。
