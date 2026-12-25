---
name: taiwan-utility-outage
description: "Taiwan utility outage platform: Taiwan Water and Taipei Water open-data water outages/low pressure, Taipower planned work power-outage notices from 24 district offices, GIS map (county-centre markers), address/road text check, official contacts (1910 / (02)8733-5678 / 1911). Sudden Taipower outages require the official per-address lookup with captcha and are not connected. 使用者要查台灣停水、降壓、計畫性停電、某地址/路名是否受影響、停水停電時間原因或官方客服電話時。Use for Taiwan water/power outage notices, address checks, outage times/reasons, and official hotlines."
---

# 台灣停水停電查詢平台（taiwan-utility-outage）

**Taiwan Utility Outage Platform** · Creator: HHHuang · License: MIT · Repo: https://github.com/thorughbred78ai-svg/taiwan-utility-outage

## 用途與觸發時機 / Purpose & when to use

整合台水停水資訊開放資料（data.gov.tw 6050，2026-12-25 實測 9 筆進行中）、北水處停水資訊開放資料（128236，實測 28 筆含未來預定）與台電 24 區營業處計畫性工作停電公開公告（實測解析去重 3,290 筆），提供影響範圍、時間、原因、聯絡資訊、GIS 圖台、地址查詢與匯出。台電突發停電需官方系統逐戶查詢＋驗證碼，未串接、不繞過、不假造。

觸發：使用者要查台灣哪裡停水／降壓／計畫性停電、某地址或路名是否在公告範圍、停水停電時間與原因、官方客服電話。Use for Taiwan water/power outage notices, address checks, times/reasons, and hotlines.

## 安裝與啟動 / Install & run

```bash
git clone https://github.com/thorughbred78ai-svg/taiwan-utility-outage.git
cd taiwan-utility-outage
cargo run --release   # http://127.0.0.1:8920
# 或下載 GitHub Releases 的 Linux x86_64 binary 直接執行
curl http://127.0.0.1:8920/api/health   # 先確認服務已啟動
```

環境變數 / Environment: `PORT`（預設 8920）、`IDLE_TIMEOUT_SECS`（預設 600，0 停用）。需求：Rust toolchain 與系統 `curl`。首次查詢抓取三來源約需數秒至十餘秒，之後快取 30 分鐘。

服務僅綁 `127.0.0.1:8920`、無登入、無金鑰、全部唯讀。Agent 呼叫前先打健康檢查；連不上先啟動服務（或確認 socket activation），不要假造結果。Health-check first; never fabricate results if the service is down.

## API 端點 / API endpoints

完整說明見 [docs/API.md](docs/API.md)；MCP 包裝方式見 [mcp/README.md](mcp/README.md)（本 repo 未內建 MCP server，以 HTTP 呼叫為準）。

| 方法 Method | 路徑 Path | 說明 Description | 輸入 Input | 輸出 Output |
|---|---|---|---|---|
| GET | `/` | 儀表板 Dashboard | - | HTML（雙語） |
| GET | `/api/health` | 健康檢查 | - | JSON |
| GET | `/api/sources` | 來源狀態（含台電突發停電未串接標示） | - | JSON sources[] |
| GET | `/api/dashboard` | 彙總（期間內/停水/停電/進行中/縣市） | `days`（預設 14） | JSON counts/by_county/sources |
| GET | `/api/outages` | 公告清單（進行中優先） | `kind,provider,county,district,q,status,days,limit` | JSON total/outages[] |
| GET | `/api/outages.geojson` | 公告 GeoJSON（縣市中心近似標記） | 同上 | FeatureCollection |
| GET | `/api/outages/{id}` | 單筆詳情 | path id | JSON outage |
| GET | `/api/address-check` | 地址／路名文字比對＋官方導向 | `q`（必填，≥2 字）,`days` | JSON matches/warning/official_guidance |
| GET | `/api/contacts` | 官方聯絡資訊 | - | JSON contacts[] |
| GET | `/api/export/outages.csv` | 公告 CSV | 同 outages 篩選 | CSV |

## curl 範例 / Examples

```bash
curl http://127.0.0.1:8920/api/health
curl 'http://127.0.0.1:8920/api/dashboard?days=14'
curl -G http://127.0.0.1:8920/api/outages -d 'kind=water' -d 'status=ongoing'
curl -G http://127.0.0.1:8920/api/outages --data-urlencode 'county=桃園市' -d 'kind=power' -d 'days=7'
curl -G http://127.0.0.1:8920/api/address-check --data-urlencode 'q=桃園市八德區友聯街'
# 地址查詢查無符合不代表沒有停水/停電，必須附 warning 與官方查詢連結回報。
curl http://127.0.0.1:8920/api/contacts
```

## 輸入輸出 / Input & output notes

- 公告物件含 `kind`（water/power）、`subtype`（outage/low_pressure/outage_and_low_pressure）、`provider`（taiwater/taipei_water/taipower）、`county/district/area/reason/category`、`start/end`（臺北時間）、`daily_window`、`households`、`contact`、`url`（官方連結）、`status`（ongoing/upcoming/ended/unknown）、`lat/lon/geo_precision`（`county_center_approx`＝縣市中心近似，非實際範圍）。
- `days` 預設 14（0＝全部，含遠期台電公告；上限 365）；已結束逾 1 天者不列入期間內結果。
- 北水處 `reason` 為空字串是上游無原因欄位，不要自行補原因；導向每筆 `url`。
- 回報結果時附資料時間、來源與非官方聲明；地址查詢必附「查無符合不代表沒有停水／停電」與官方連結。

## 限制 / Limitations

- 非官方發布；查無符合不代表沒有停水／停電，緊急狀況撥打 119。
- 台水開放資料以進行中為主，未含未來預定停水；台電僅計畫性工作停電，突發停電未串接（驗證碼）、不假造。
- 地圖標記為縣市中心近似位置，非實際影響範圍；地址查詢為文字比對，非門牌級判定。
- 上游快取 30 分鐘，失敗保留舊資料標 `stale`／`error`；勿把舊值或失敗講成即時或無停水停電。

## 安全 / Safety

僅綁 127.0.0.1、無金鑰、全部唯讀端點，無寫入操作。地址查詢輸入僅做文字比對、不落地儲存；不要把使用者的電號、完整門牌等個人資料寫入日誌或公開回報。

- 不要把任何金鑰/token 寫入本檔、README、程式碼或 commit；範例一律佔位符。Never commit keys/tokens; use placeholders in docs and examples.
- 本工具為輔助參考，AI 產出須經使用者專業判斷，不得作為行政處分之唯一依據。AI output requires professional human judgment and must not be the sole basis for official decisions.

## 雙語摘要 / Bilingual summary

- 繁體中文：台灣停水停電查詢平台，本機 Rust axum 服務（`http://127.0.0.1:8920`）；先健康檢查、再呼叫、結果附來源與非官方聲明；查無符合不代表沒有停水／停電，突發停電導向台電官方系統或 1911。
- English: Taiwan Utility Outage Platform, a local Rust axum service at `http://127.0.0.1:8920`. Health-check first and report sources with the not-official disclaimer; no match does not mean no outage, and sudden power outages go to Taipower's official system or 1911.
