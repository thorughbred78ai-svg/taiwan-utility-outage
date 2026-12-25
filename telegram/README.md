# Telegram 查詢與推播範例 / Telegram query & push example

以 Python 標準函式庫（免安裝套件）串接本機 `taiwan-utility-outage` REST API，提供 Telegram 指令查詢與新公告訂閱推播。非官方發布；查無符合不代表沒有停水／停電，以官方公告為準。

A standard-library-only Python example that connects this platform's local REST API to Telegram for command queries and new-notice subscription pushes. Not an official release; no match does not mean there is no outage.

## 安全 / Security

- Bot token 只從環境變數 `TELEGRAM_BOT_TOKEN` 讀取，**不要寫入 repo、不要貼到公開聊天室**。
- 只有 `TELEGRAM_ALLOWED_CHAT_IDS` 白名單內的 chat 可查詢與訂閱；未授權者僅能用 `/id` 取得自己的 chat id。
- 訂閱狀態存於本機 `telegram_subscriptions.json`（已列入 `telegram/.gitignore`），不含 token。

The token is read only from `TELEGRAM_BOT_TOKEN`; never commit it. Only allow-listed chat IDs can query or subscribe; others can only use `/id`.

## 啟動 / Run

先啟動平台（`http://127.0.0.1:8920`），向 BotFather 建立自己的 bot，然後：

```bash
export TELEGRAM_BOT_TOKEN='（向 BotFather 取得，勿提交）'
export TELEGRAM_ALLOWED_CHAT_IDS='（你的 chat id，多個以逗號分隔）'
python3 telegram/bot.py
```

不知道 chat id 時，先只設 token 啟動，對 bot 傳 `/id`，再把回覆值加入白名單並重新啟動。

可選環境變數：`OUTAGE_API_BASE`（預設 `http://127.0.0.1:8920`）、`TELEGRAM_PUSH_INTERVAL_SECS`（推播檢查間隔，預設 1800 秒）、`TELEGRAM_STATE_PATH`。

## 指令 / Commands

| 指令 | 說明 |
|---|---|
| `/dashboard` | 近 14 天彙總 |
| `/water [縣市或關鍵字]` | 停水／降壓公告 |
| `/power [縣市或關鍵字]` | 計畫性停電公告 |
| `/outages [關鍵字]` | 全部公告 |
| `/address <地址或路名>` | 地址文字比對 |
| `/contacts` | 台水 1910、北水處、台電 1911 |
| `/subscribe [縣市或關鍵字]` | 訂閱新公告推播（以目前公告為基準，不補推舊公告） |
| `/unsubscribe`、`/subscriptions` | 取消／查看訂閱 |
| `/id` | 顯示 chat id |

也可直接輸入「停水」「停電」「聯絡」「彙總」。

## 測試 / Test

```bash
python3 telegram/bot.py --self-test          # 離線邏輯測試
python3 -m unittest discover -s telegram -v  # 單元測試（含 mock 推播去重）
python3 telegram/bot.py --dry-run            # 查詢本機 API 並印出，不連 Telegram
```

## 限制 / Limitations

- 範例採 long polling、單機 JSON 狀態，適合個人／小規模使用；多人正式服務請改 webhook、資料庫與權限控管。
- 推播依平台公告 id 去重；上游資料延遲或平台未啟動時不會推播。
- 台電突發停電未串接（需官方逐戶查詢）；本範例僅涵蓋平台既有資料。
