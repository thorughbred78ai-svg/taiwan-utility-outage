# Taiwan Utility Outage — Water and power outages by address

> **Pain point:** Outage notices are scattered by utility. This maps water and planned power outages with address lookup and official contacts.

[English](#english) | [繁體中文](#zh-tw)

**One-line install:** `git clone https://github.com/thorughbred78ai-svg/taiwan-utility-outage && cd taiwan-utility-outage && cargo run --release → http://127.0.0.1:8920`

![screenshot](docs/screenshot.png)

**Ecosystem:** [Taiwan GIS AI](https://github.com/thorughbred78ai-svg/taiwan-gis-ai) · [Gov Data MCP](https://github.com/thorughbred78ai-svg/taiwan-gov-data-mcp) · [Showcase](https://thorughbred78ai-svg.github.io/)

---

<a id="zh-tw"></a>

# 台灣停水停電查詢平台（taiwan-utility-outage）

[繁體中文](#繁體中文) | [English](#english)

## 繁體中文

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE) [![Release](https://img.shields.io/github/v/release/thorughbred78ai-svg/taiwan-utility-outage)](https://github.com/thorughbred78ai-svg/taiwan-utility-outage/releases) [![Rust](https://img.shields.io/badge/Rust-axum-orange?logo=rust&logoColor=white)](https://www.rust-lang.org/) [![Taiwan Water Open Series](https://img.shields.io/badge/Taiwan%20Water-Open%20Series-0d6e9f)](https://github.com/thorughbred78ai-svg/taiwan-utility-outage)

![主畫面截圖 Screenshot](docs/screenshot.png)

**一行啟動 / Quick start：** `git clone https://github.com/thorughbred78ai-svg/taiwan-utility-outage.git && cd taiwan-utility-outage && cargo run --release`，然後開啟 <http://127.0.0.1:8920>。預編譯 binary（Linux x86_64）見 [Releases](https://github.com/thorughbred78ai-svg/taiwan-utility-outage/releases)。

創作者：HHHuang。授權：MIT（見 LICENSE）。無 header logo、無金鑰、無個人資料。

> **非官方發布。** 查無符合不代表沒有停水／停電。台電突發停電需至官方系統以地址／電號查詢（本平台未串接、不繞過驗證碼、不假造即時資料）；實際影響範圍與時間以官方公告為準，緊急狀況撥打 119。程式／AI 輸出須經專業判斷，不得作為行政處分之唯一依據。

Rust axum 單一服務（綁 `127.0.0.1:8920`、前端內嵌、免金鑰），整合台水與北水處停水開放資料、台電 24 區營業處計畫性工作停電公告，提供影響範圍、時間、原因、聯絡資訊、GIS 圖台、地址查詢與 CSV／GeoJSON 匯出。

## 資料來源（2026-12-25 實測）

| 來源 | 上游 | 金鑰／登入 | 實測結果 | 本服務 API |
|---|---|---|---|---|
| 台灣自來水公司停水資訊 | data.gov.tw 資料集 6050；`web.water.gov.tw/wateroffapi/openData/export/json` | 免 | 200，9 筆進行中案件（停水／降壓、原因、影響戶數、廠所電話）；以進行中為主，未含未來預定停水 | `GET /api/outages?provider=taiwater` |
| 臺北自來水事業處停水資訊 | data.gov.tw 資料集 128236；`webs.water.gov.taipei/apps/outage.asmx/outageOpenData` | 免 | 200，28 筆（含未來預定、每日時段、官方地圖連結；無原因欄位） | `GET /api/outages?provider=taipei_water` |
| 台電計畫性工作停電公告 | 官方專區 24 區營業處公開公告頁 `service.taipower.com.tw/branch/<dXXX>/xcnotice` | 免登入、免驗證碼 | 24 區處合計 3,308 列，解析去重後 3,290 筆（含遠期日期，預設顯示近 14 天 2,128 筆） | `GET /api/outages?provider=taipower` |
| 台電突發停電查詢及通報 | `service.taipower.com.tw/nds/` | 地址／電號＋驗證碼 | **未串接**；不繞過驗證碼、不假造即時停電資料，僅官方連結導向 | `GET /api/sources` 標示；地址查詢附官方連結 |

上游快取 30 分鐘；單一來源抓取失敗時保留該來源舊資料並標 `stale`／`error`，不把失敗講成無停水停電。台電主站對非瀏覽器 User-Agent 回 403，計畫性公告頁以一般瀏覽器 UA 讀取公開頁面。2026-12-25 18:25 整合實測：近 14 天共 2,165 筆（停水／降壓 37、計畫性停電 2,128）、進行中 10 筆、未來 24 小時開始 163 筆、21 縣市。

## 聯絡資訊（2026-12-25 於官方網站核對）

| 單位 | 24 小時客服 | 備註 |
|---|---|---|
| 台灣自來水公司 | **1910** | 臺北市市話改撥 02-89780837，通話限制五分鐘；供水轄區未包含臺北市及新北市永和、新店全部、汐止、中和、三重部分地區 |
| 臺北自來水事業處 | **(02)8733-5678** | 代表號 (02)2366-8388；供水臺北市及新北市永和、新店全部與汐止、中和、三重部分地區 |
| 台灣電力公司 | **1911** | 免付費（公共電話除外），通話時間限制 5 分鐘；總機 02-23651234 |

## 功能

- 儀表板：期間內案件、停水／降壓、計畫性停電、進行中、未來 24 小時開始、受影響縣市與縣市彙總
- GIS 圖台：MapLibre GL JS，OpenStreetMap／國土測繪中心 NLSC 電子地圖底圖；藍＝停水、淺藍＝降壓、橘＝計畫性停電，點選詳情。**官方資料未提供影響範圍座標，標記置於縣市中心附近（同縣市分散），僅供縣市層級瀏覽，絕非實際停水／停電範圍**
- 地址查詢：縣市／行政區／路名文字比對公告範圍，附三單位官方查詢連結與客服電話；查無符合不代表沒有停水／停電
- 篩選：類型（停水／停電）、單位（台水／北水處／台電）、縣市、狀態（進行中／即將開始／已結束）、天數（3–60，預設 14）、關鍵字；清單進行中優先
- 案件詳情：單位、廠所／區處、縣市／行政區、時間（多日時段標明每日時段）、類別、原因、影響範圍、影響戶數、聯絡電話、官方連結
- 匯出：CSV、GeoJSON（標記精度標示 `county_center_approx`）
- 雙語介面：繁體中文／English 即時切換（localStorage `taiwan-utility-outage-lang`）；官方公告文字與專有名詞維持原文

## REST API

完整說明見 [docs/API.md](docs/API.md)。

```text
GET /api/health
GET /api/sources
GET /api/dashboard?days=14
GET /api/outages?kind=water|power&provider=taiwater|taipei_water|taipower&county=&district=&q=&status=ongoing|upcoming|ended&days=14&limit=200
GET /api/outages.geojson?...（同上篩選）
GET /api/outages/{id}
GET /api/address-check?q=<縣市>八德區友聯街&days=14
GET /api/contacts
GET /api/export/outages.csv?...（同上篩選）
```

全部為唯讀端點，無寫入端點。

## AI Agent / Skill / MCP

- [SKILL.md](SKILL.md)：agent 觸發條件、安裝啟動、API 表與 curl 範例、輸入輸出、限制與安全（雙語摘要）。
- [docs/API.md](docs/API.md)：依實際路由盤點的完整 API 文件。
- [mcp/README.md](mcp/README.md)：**本 repo 未內建 MCP server**，誠實標示現況，附建議 tool 映射與 HTTP-to-MCP wrapper 範例（未隨專案發布／測試）。

## Telegram 查詢與推播範例

[`telegram/`](telegram/) 提供標準函式庫 Python Bot 範例：`/water`、`/power`、`/address`、`/contacts` 指令查詢與新公告訂閱推播。token 只走環境變數、chat id 白名單，詳見 [telegram/README.md](telegram/README.md)。

## 建置與執行

需求：Rust toolchain、系統 `curl`（上游抓取子程序）。

```bash
cargo build --release
./target/release/taiwan-utility-outage
# http://127.0.0.1:8920（PORT 可改埠）
cargo test
```

首次查詢需抓取三來源（台電 24 區處公告頁），約需數秒至十餘秒；之後 30 分鐘快取。

## systemd socket activation（閒置自動停）

程式支援 systemd socket activation（無額外依賴）：`taiwan-utility-outage.socket` 常駐監聽 `127.0.0.1:8920`，第一個連線才喚醒 service（fd 3 傳入 listening socket）；閒置超過 `IDLE_TIMEOUT_SECS` 秒（unit 預設 600，設 0 停用）自行 exit 0，下次連線再喚醒。直接執行 binary 則照常自行 bind。unit 範例在 [`systemd/`](systemd/)（路徑為作者機器佈局，複製後請改 ExecStart / WorkingDirectory）：

```bash
cp systemd/taiwan-utility-outage.service systemd/taiwan-utility-outage.socket ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user disable --now taiwan-utility-outage.service   # service 不要 enable
systemctl --user enable --now taiwan-utility-outage.socket     # 只 enable socket
curl http://127.0.0.1:8920/api/health
```

## 記憶體分配器

全域分配器採 [mimalloc](https://github.com/microsoft/mimalloc)（feature `mimalloc`，預設啟用）；`cargo build --release --no-default-features` 可改回系統分配器。小型服務建議 `MIMALLOC_ARENA_EAGER_COMMIT=0` 與 `MIMALLOC_PURGE_DELAY=0` 降低閒置 RSS（systemd unit 已設定）。

## 限制

- 非官方發布；查無符合不代表沒有停水／停電，實際範圍與時間以官方公告為準
- 台水開放資料以進行中案件為主，未含未來預定停水；預定停水請用官方停水資訊查詢系統
- 北水處開放資料無原因欄位；原因請點每筆官方地圖／公告連結
- 台電僅串接計畫性工作停電公開公告；突發停電需官方系統逐戶查詢（驗證碼），未串接、不假造
- 台電公告含遠期／疑似誤植日期，預設僅顯示近 14 天，可調整天數
- 地圖標記為縣市中心近似位置，非實際影響範圍；地址查詢為文字比對，非門牌級判定
- 上游更新頻率與可用性由原機關決定；快取 30 分鐘，抓取失敗標 stale／error
- 資料著作權歸原提供機關所有

## 相關專案

| 專案 | 說明 | 埠 |
|---|---|---|
| [taiwan-water-level-alert](https://github.com/thorughbred78ai-svg/taiwan-water-level-alert) | 台灣水位警戒／淹水感測整合平台 | 8917 |
| [taiwan-public-works-map](https://github.com/thorughbred78ai-svg/taiwan-public-works-map) | 台灣公共工程地圖 | — |
| [taoyuan-impact](https://github.com/thorughbred78ai-svg/taoyuan-impact) | 桃園災害影響評估平台 | 8888 |

---

## English

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE) [![Release](https://img.shields.io/github/v/release/thorughbred78ai-svg/taiwan-utility-outage)](https://github.com/thorughbred78ai-svg/taiwan-utility-outage/releases) [![Rust](https://img.shields.io/badge/Rust-axum-orange?logo=rust&logoColor=white)](https://www.rust-lang.org/)

![Screenshot](docs/screenshot.png)

**Quick start:** `git clone https://github.com/thorughbred78ai-svg/taiwan-utility-outage.git && cd taiwan-utility-outage && cargo run --release`, then open <http://127.0.0.1:8920>. Prebuilt Linux x86_64 binaries are on [Releases](https://github.com/thorughbred78ai-svg/taiwan-utility-outage/releases).

Creator: HHHuang. License: MIT OR Apache-2.0 (see LICENSE). No header logo, no keys, no personal data.

> **Not an official release.** No match does not mean there is no water or power outage. Sudden Taipower outages require the official per-address/account lookup (not connected here; no captcha bypass, no fabricated realtime data). Official notices prevail for scope and timing; call 119 in an emergency. Program/AI output requires professional human judgment and must not be the sole basis for official decisions.

A single Rust axum service (bound to `127.0.0.1:8920`, embedded frontend, no keys) integrating Taiwan Water and Taipei Water outage open data with Taipower planned work outage notices from all 24 district offices: affected areas, times, reasons, contacts, a GIS map, address check, and CSV/GeoJSON export.

### Data sources (verified 2026-12-25)

| Source | Upstream | Key/login | Verified result | API |
|---|---|---|---|---|
| Taiwan Water outage info | data.gov.tw dataset 6050; `web.water.gov.tw/wateroffapi/openData/export/json` | None | HTTP 200, 9 ongoing cases (outage/low pressure, reason, households, plant phone); mainly ongoing, excludes future planned outages | `GET /api/outages?provider=taiwater` |
| Taipei Water outage info | data.gov.tw dataset 128236; `webs.water.gov.taipei/apps/outage.asmx/outageOpenData` | None | HTTP 200, 28 cases (future planned, daily windows, official map links; no reason field) | `GET /api/outages?provider=taipei_water` |
| Taipower planned work outages | Official public notice pages of 24 district offices, `service.taipower.com.tw/branch/<dXXX>/xcnotice` | No login/captcha | 3,308 rows across 24 offices, 3,290 after parsing/dedup (includes far-future dates; 2,128 within the default 14-day window) | `GET /api/outages?provider=taipower` |
| Taipower sudden-outage lookup | `service.taipower.com.tw/nds/` | Address/account + captcha | **Not connected**; no captcha bypass, no fabricated realtime data, official link only | Marked in `GET /api/sources`; address check links to it |

Upstream cache is 30 minutes; a failed source keeps its previous records marked `stale`/`error` and is never presented as "no outage". Taipower's main site returns 403 to non-browser User-Agents, so public notice pages are read with a regular browser UA. Integration check at 2026-12-25 18:25: 2,165 cases within 14 days (37 water, 2,128 planned power), 10 ongoing, 163 starting within 24 hours, 21 counties.

### Official contacts (verified on official sites, 2026-12-25)

| Provider | 24-hour hotline | Notes |
|---|---|---|
| Taiwan Water Corporation | **1910** | From a Taipei landline dial 02-89780837 instead (5-minute limit); service area excludes Taipei City and parts of New Taipei |
| Taipei Water Department | **(02)8733-5678** | Main line (02)2366-8388; serves Taipei City and parts of New Taipei |
| Taiwan Power Company | **1911** | Toll-free except payphones, 5-minute call limit; main line 02-23651234 |

### Features

- Dashboard: cases in window, water, planned power, ongoing, starting in 24h, counties affected and per-county totals
- GIS map: MapLibre GL JS with OpenStreetMap / NLSC basemaps; blue = water outage, light blue = low pressure, orange = planned power outage. **Official data has no affected-area coordinates; markers sit near county centres (spread within the county) for county-level browsing only and are never the actual outage area**
- Address check: county/district/road text matching against notice areas, with official lookup links and hotlines; no match does not mean no outage
- Filters: type, provider, county, status (ongoing/upcoming/ended), days (3-60, default 14), keyword; ongoing cases listed first
- Case detail: provider, plant/district office, county/district, time (daily windows marked), category, reason, affected area, households, contact, official link
- Export: CSV and GeoJSON (precision labelled `county_center_approx`)
- Bilingual UI: Traditional Chinese / English switch (localStorage `taiwan-utility-outage-lang`); official notice text and proper nouns stay in the original language

### REST API

See [docs/API.md](docs/API.md) for the full reference.

```text
GET /api/health
GET /api/sources
GET /api/dashboard?days=14
GET /api/outages?kind=water|power&provider=taiwater|taipei_water|taipower&county=&district=&q=&status=ongoing|upcoming|ended&days=14&limit=200
GET /api/outages.geojson?... (same filters)
GET /api/outages/{id}
GET /api/address-check?q=<address or road>&days=14
GET /api/contacts
GET /api/export/outages.csv?... (same filters)
```

All endpoints are read-only; there are no write endpoints.

### AI Agent / Skill / MCP

- [SKILL.md](SKILL.md): trigger conditions, install/run, API table with curl examples, I/O notes, limitations and safety (bilingual summary).
- [docs/API.md](docs/API.md): full API reference from the actual routes.
- [mcp/README.md](mcp/README.md): **this repo does not ship an MCP server**; current state stated honestly, with a suggested tool mapping and an HTTP-to-MCP wrapper example (not shipped or tested with this project).

### Telegram query & push example

[`telegram/`](telegram/) contains a standard-library Python bot example: `/water`, `/power`, `/address`, `/contacts` queries plus new-notice subscription pushes. Token via environment only, chat-ID allow-list; see [telegram/README.md](telegram/README.md).

### Build and run

Requires a Rust toolchain and system `curl` (upstream fetch subprocess).

```bash
cargo build --release
./target/release/taiwan-utility-outage
# http://127.0.0.1:8920 (PORT overrides the port)
cargo test
```

The first query fetches all three sources (including 24 Taipower branch pages) and takes several seconds; results are then cached for 30 minutes.

### systemd socket activation (idle auto-stop)

Socket activation is supported with no extra dependencies: `taiwan-utility-outage.socket` listens on `127.0.0.1:8920` and wakes the service on first connection (listening socket passed as fd 3); the service exits 0 after `IDLE_TIMEOUT_SECS` idle seconds (unit default 600, set 0 to disable) and wakes again on the next connection. Running the binary directly binds normally. Example units are in [`systemd/`](systemd/) (paths follow the author's machine layout; adjust ExecStart / WorkingDirectory after copying):

```bash
cp systemd/taiwan-utility-outage.service systemd/taiwan-utility-outage.socket ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user disable --now taiwan-utility-outage.service   # do not enable the service
systemctl --user enable --now taiwan-utility-outage.socket     # enable only the socket
curl http://127.0.0.1:8920/api/health
```

### Memory allocator

The global allocator is [mimalloc](https://github.com/microsoft/mimalloc) (feature `mimalloc`, on by default); `cargo build --release --no-default-features` reverts to the system allocator. For small services, `MIMALLOC_ARENA_EAGER_COMMIT=0` and `MIMALLOC_PURGE_DELAY=0` reduce idle RSS (already set in the systemd unit).

### Limitations

- Not an official release; no match does not mean no outage, and official notices prevail
- Taiwan Water open data is mainly ongoing cases and excludes future planned outages; use the official inquiry system for those
- Taipei Water open data has no reason field; see each official map/notice link
- Taipower coverage is planned work outage notices only; sudden outages need the official per-address lookup (captcha) and are not connected or fabricated
- Taipower notices include far-future or possibly mistyped dates; the default view is the next 14 days
- Map markers are approximate county-centre positions, not affected areas; address check is text matching, not address-level determination
- Upstream update frequency and availability are up to the agencies; 30-minute cache, failures marked stale/error
- Data copyright belongs to the providing agencies

## 地圖引擎 / Map engine

- 繁體中文：互動地圖使用 MapLibre GL JS 4.7.1 與 OpenFreeMap 向量圖磚（OpenStreetMap 資料）；NLSC 臺灣通用電子地圖與 WMS 疊圖仍可切換。縮放、拖曳、popup 與搜尋行為維持不變；無資料或無法判讀時不標示安全。
- English: Interactive maps use MapLibre GL JS 4.7.1 with OpenFreeMap vector tiles (OpenStreetMap data); NLSC e-Map raster and WMS overlays remain switchable. Zoom, pan, popups and search are preserved; missing or cannot-judge data is never shown as safe.

## Bind address / 綁定位址

By default the server binds `127.0.0.1` on its default port. Set `PORT` to change the port, or `BIND_ADDR=host:port` to override the full bind address (e.g. `BIND_ADDR=127.0.0.1:9000`). If the address is already in use, the program prints an error and exits non-zero. Binding a non-loopback address exposes the service to your network — do so only intentionally.

預設綁定 `127.0.0.1` 與預設埠。可用 `PORT` 改埠，或以 `BIND_ADDR=host:port` 覆寫完整綁定位址（例如 `BIND_ADDR=127.0.0.1:9000`）。位址已被占用時，程式會印出錯誤並以非零狀態退出。綁定非 loopback 位址會將服務暴露於網路，請僅在有意為之時使用。

---

## Offline behaviour / 離線行為

- 繁體中文：本機服務可離線啟動，但前端 CDN 資源與地圖圖磚需連網，離線時地圖可能空白、部分前端功能不可用；上游即時資料亦需連線至官方來源，斷網或來源失敗時資料無法更新、可能缺漏或過期，不得視為即時狀態或安全結論（無法判讀不等於安全）。本套未提供 service worker 離線快取。
- English: The local service starts offline, but CDN assets and map tiles need connectivity, so offline the map may be blank and some front-end features unavailable; upstream realtime data also requires reaching the official sources, and when the network or a source fails the data cannot update and may be missing or stale — never treat it as live state or a safety conclusion (cannot-judge is not safe). No service-worker offline cache is provided.

## 日夜主題／六語／本機 AI（批次 B）/ Theme, six languages, local AI

- Primer+Linear 日間／夜間切換（hh-theme-v1，附加 CSS/JS，不改原操作；地圖圖磚/canvas/狀態色維持原色，深色非全頁）。
- 六語 UI（繁中/English/日本語/한국어/Français/Deutsch，`?lang=ja|ko|fr|de`）：部分翻譯，僅主要文案，未譯處維持繁中/英文並於 UI 標示。
- 本機 AI：摘要/分類/問答/異常偵測/報告草稿，Ollama qwen 優先、信心<0.80或複雜才升級雲端（機密永不升級、無雲端金鑰 cannot_judge、高風險人工確認、負載與 90°C 溫度降載/延後、啟停閘門）。詳見 [docs/AI.md](docs/AI.md)。
- 證據：`GET /api/evidence`，未記錄逐筆來源為 cannot_judge，不代表安全。PMTiles：`GET /api/pmtiles` 目前 cannot_judge（writer 已納入、collection 未接線，絕不回空檔）。
- 離線行為見上方離線小節；主題/六語/AI 卡為本機附加資源，AI 推論需本機 Ollama，雲端升級需操作者自備金鑰（mode 600，勿入 repo）。
- 截圖缺口：`docs/screenshot.png` 為改版前畫面（未含日夜切換與 AI 卡），待實機重拍，未偽造新圖。
