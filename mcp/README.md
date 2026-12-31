# MCP 調用說明 / MCP Invocation — taiwan-utility-outage

台灣停水停電查詢平台 / Taiwan Utility Outage Platform · Creator: HHHuang · MIT

## 現況（誠實標示）/ Current state

**本 repo 未內建 MCP server**，也未發布 MCP 套件。服務本體是本機 HTTP（Rust axum，`http://127.0.0.1:8920`）；AI Agent 目前應直接以 HTTP/curl 呼叫（見 [../SKILL.md](../SKILL.md) 與 [../docs/API.md](../docs/API.md)）。若你的 MCP host 需要 tool 介面，可用任一通用 HTTP-to-MCP wrapper 把下表端點逐一映射為 tool；映射是呼叫端設定，不是本 repo 提供的程式，下方 wrapper 範例**未隨專案發布、未經本專案測試**。

**This repo does not ship an MCP server** and publishes no MCP package. Call the local HTTP API directly, or map the endpoints below to tools with a generic HTTP-to-MCP wrapper on the caller side. The wrapper example below is **not shipped or tested with this project**.

## 建議 tool 映射 / Suggested tool mapping

| Tool 名稱（建議） | 對應 HTTP | 用途 | 寫入？ |
|---|---|---|---|
| `taiwan_utility_outage_get_api_health` | GET `/api/health` | 健康檢查 | 否 |
| `taiwan_utility_outage_get_api_sources` | GET `/api/sources` | 來源狀態（含台電突發停電未串接） | 否 |
| `taiwan_utility_outage_get_api_dashboard` | GET `/api/dashboard` | 彙總 | 否 |
| `taiwan_utility_outage_get_api_outages` | GET `/api/outages` | 公告清單篩選 | 否 |
| `taiwan_utility_outage_get_api_outages_geojson` | GET `/api/outages.geojson` | 公告 GeoJSON | 否 |
| `taiwan_utility_outage_get_api_address_check` | GET `/api/address-check` | 地址／路名文字比對＋官方導向 | 否 |
| `taiwan_utility_outage_get_api_contacts` | GET `/api/contacts` | 官方聯絡資訊 | 否 |

全部端點唯讀，無寫入型 tool。

## Wrapper 設定要點 / Wrapper configuration notes

- Base URL 固定 `http://127.0.0.1:8920`；先以 `GET /api/health` 健康檢查，服務未啟動時回報錯誤，不要回傳假造資料。
- Tool 的 input schema 直接採 [../docs/API.md](../docs/API.md) 的篩選參數表；輸出原樣回傳 JSON/CSV/GeoJSON，錯誤時回傳 HTTP 狀態碼與錯誤訊息。
- 本服務無金鑰；不要為了遠端 MCP 把服務改綁公網位址，wrapper 與服務應在同一台機器。
- 回報地址查詢結果時必須附「查無符合不代表沒有停水／停電」與官方查詢連結；突發停電導向台電官方系統或 1911，不要宣稱已查詢即時停電狀態。

## HTTP-to-MCP wrapper 範例（未隨專案發布/測試）/ Wrapper example (not shipped or tested)

以下為呼叫端自行撰寫的示意（Python 標準函式庫），把兩個唯讀端點包成函式；實際 MCP server 框架（stdio/HTTP transport、tool schema 註冊）由呼叫端依其 host 文件實作：

```python
import json, urllib.parse, urllib.request

BASE = "http://127.0.0.1:8920"

def call(path, params=None):
    url = BASE + path
    if params:
        url += "?" + urllib.parse.urlencode(params)
    with urllib.request.urlopen(url, timeout=60) as r:
        return json.load(r)

# Tool: taiwan_utility_outage_get_api_outages
def get_outages(kind="", county="", days=14, limit=50):
    params = {"days": days, "limit": limit}
    if kind:
        params["kind"] = kind
    if county:
        params["county"] = county
    return call("/api/outages", params)

# Tool: taiwan_utility_outage_get_api_address_check
def address_check(q, days=14):
    # No match does not mean no outage; keep warning + official_guidance.
    return call("/api/address-check", {"q": q, "days": days})
```

## 直接呼叫範例 / Direct call examples

```bash
curl http://127.0.0.1:8920/api/health
curl 'http://127.0.0.1:8920/api/dashboard?days=14'
curl -G http://127.0.0.1:8920/api/address-check --data-urlencode 'q=<縣市>八德區友聯街'
```

## 限制 / Limitations

- 非官方發布；查無符合不代表沒有停水／停電。
- 台水開放資料未含未來預定停水；北水處無原因欄位；台電突發停電未串接（驗證碼）。
- 地圖標記為縣市中心近似位置；上游快取 30 分鐘，失敗標 stale/error。
