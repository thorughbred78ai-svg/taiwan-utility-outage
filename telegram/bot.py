#!/usr/bin/env python3
"""Telegram query/push example for taiwan-utility-outage.

Standard library only. The bot token is read from the environment and is
never stored in this repository. Only chat IDs listed in
TELEGRAM_ALLOWED_CHAT_IDS may query outage data or subscribe to pushes.
"""
from __future__ import annotations

import argparse
import json
import os
import sys
import time
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any

API_BASE = os.environ.get("OUTAGE_API_BASE", "http://127.0.0.1:8920").rstrip("/")
STATE_PATH = Path(os.environ.get("TELEGRAM_STATE_PATH", "telegram_subscriptions.json"))
PUSH_INTERVAL_SECS = int(os.environ.get("TELEGRAM_PUSH_INTERVAL_SECS", "1800"))
MAX_MESSAGE = 3900

HELP = """台灣停水停電查詢 / Taiwan utility outages
/dashboard - 彙總
/water [縣市或關鍵字] - 停水／降壓
/power [縣市或關鍵字] - 計畫性停電
/outages [關鍵字] - 全部公告
/address <地址或路名> - 地址文字比對
/contacts - 官方聯絡資訊
/subscribe [縣市或關鍵字] - 訂閱新公告推播
/unsubscribe - 取消訂閱
/subscriptions - 查看訂閱
/id - 顯示 chat id（設定白名單用）
也可直接輸入：停水、停電、聯絡
查無符合不代表沒有停水／停電；以官方公告為準。"""


def allowed_chat_ids() -> set[str]:
    raw = os.environ.get("TELEGRAM_ALLOWED_CHAT_IDS", "")
    return {part.strip() for part in raw.split(",") if part.strip()}


def is_authorized(chat_id: Any) -> bool:
    return str(chat_id) in allowed_chat_ids()


def api_get(path: str, params: dict[str, Any] | None = None) -> dict[str, Any]:
    url = API_BASE + path
    if params:
        url += "?" + urllib.parse.urlencode(params)
    req = urllib.request.Request(url, headers={"Accept": "application/json"})
    with urllib.request.urlopen(req, timeout=90) as resp:
        return json.loads(resp.read().decode("utf-8"))


def clip(text: str) -> str:
    return text if len(text) <= MAX_MESSAGE else text[: MAX_MESSAGE - 20] + "\n…（已截斷）"


def format_outage(item: dict[str, Any]) -> str:
    icon = "💧" if item.get("kind") == "water" else "⚡"
    title = item.get("category") or ("停水" if item.get("kind") == "water" else "停電")
    lines = [f"{icon} {title}｜{item.get('provider_name', '')} {item.get('unit', '')}".strip()]
    place = "".join(str(item.get(k) or "") for k in ("county", "district"))
    if place:
        lines.append(f"地區：{place}")
    if item.get("start") or item.get("end"):
        lines.append(f"時間：{item.get('start', '?')} ～ {item.get('end', '?')}")
    if item.get("area"):
        lines.append(f"範圍：{item['area']}")
    if item.get("reason"):
        lines.append(f"原因：{item['reason']}")
    if item.get("households") is not None:
        lines.append(f"影響戶數：{item['households']}")
    if item.get("contact"):
        lines.append(f"聯絡：{item['contact']}")
    if item.get("url"):
        lines.append(f"官方：{item['url']}")
    return "\n".join(lines)


def format_outages(data: dict[str, Any], heading: str, limit: int = 5) -> str:
    items = data.get("outages") or data.get("matches") or []
    total = data.get("total", data.get("total_matches", len(items)))
    if not items:
        return f"{heading}\n查無符合公告。查無不代表沒有停水／停電，請以官方查詢為準。"
    body = "\n\n".join(format_outage(item) for item in items[:limit])
    return clip(f"{heading}（共 {total} 筆，顯示 {min(limit, len(items))} 筆）\n\n{body}")


def format_dashboard(data: dict[str, Any]) -> str:
    return (
        "📊 停水停電彙總\n"
        f"期間：近 {data.get('days', 14)} 天\n"
        f"總計：{data.get('total', 0)}｜停水／降壓：{data.get('water', 0)}｜計畫性停電：{data.get('power', 0)}\n"
        f"進行中：{data.get('ongoing', 0)}｜即將開始：{data.get('upcoming', 0)}｜"
        f"24 小時內開始：{data.get('starting_next_24h', 0)}\n"
        f"受影響縣市：{data.get('counties_affected', 0)}\n"
        "查無符合不代表沒有停水／停電；以官方公告為準。"
    )


def format_contacts(data: dict[str, Any]) -> str:
    lines = ["☎️ 官方聯絡資訊"]
    for c in data.get("contacts", []):
        lines.append(f"{c.get('name_zh', c.get('provider', ''))}：{c.get('hotline', '')}")
        if c.get("url"):
            lines.append(str(c["url"]))
    return clip("\n".join(lines))


def load_state() -> dict[str, Any]:
    if not STATE_PATH.exists():
        return {"subscriptions": {}}
    try:
        data = json.loads(STATE_PATH.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return {"subscriptions": {}}
    if not isinstance(data.get("subscriptions"), dict):
        data["subscriptions"] = {}
    return data


def save_state(state: dict[str, Any]) -> None:
    tmp = STATE_PATH.with_suffix(STATE_PATH.suffix + ".tmp")
    tmp.write_text(json.dumps(state, ensure_ascii=False, indent=2), encoding="utf-8")
    tmp.replace(STATE_PATH)


def matching_outages(keyword: str = "") -> list[dict[str, Any]]:
    params: dict[str, Any] = {"days": 14, "limit": 500}
    if keyword:
        params["q"] = keyword
    return api_get("/api/outages", params).get("outages", [])


def subscribe(chat_id: Any, keyword: str, state: dict[str, Any]) -> str:
    items = matching_outages(keyword)
    state["subscriptions"][str(chat_id)] = {
        "keyword": keyword,
        "seen_ids": [str(item.get("id")) for item in items if item.get("id")],
    }
    save_state(state)
    scope = keyword or "全部"
    return f"已訂閱「{scope}」新公告推播（目前 {len(items)} 筆作為基準，不補推舊公告）。"


def new_push_messages(state: dict[str, Any]) -> list[tuple[str, str]]:
    """Return (chat_id, text) for newly seen matching outages; updates state."""
    messages: list[tuple[str, str]] = []
    changed = False
    for chat_id, sub in list(state.get("subscriptions", {}).items()):
        keyword = str(sub.get("keyword") or "")
        items = matching_outages(keyword)
        seen = set(sub.get("seen_ids") or [])
        fresh = [item for item in items if str(item.get("id")) not in seen]
        if fresh:
            messages.append((chat_id, format_outages(
                {"total": len(fresh), "outages": fresh},
                f"🔔 新停水／停電公告（{keyword or '全部'}）",
            )))
        sub["seen_ids"] = [str(item.get("id")) for item in items if item.get("id")]
        changed = True
    if changed:
        save_state(state)
    return messages


def handle_text(chat_id: Any, text: str, state: dict[str, Any]) -> str:
    text = (text or "").strip()
    if text in {"/id", "id"}:
        return f"chat id: {chat_id}\n請將此值加入 TELEGRAM_ALLOWED_CHAT_IDS 後重新啟動。"
    if not is_authorized(chat_id):
        return "未授權的 chat。請先傳 /id，並由管理者加入白名單。"
    aliases = {"停水": "/water", "停電": "/power", "聯絡": "/contacts", "彙總": "/dashboard"}
    if text in aliases:
        text = aliases[text]
    parts = text.split(maxsplit=1)
    command = parts[0].split("@", 1)[0].lower() if parts else ""
    arg = parts[1].strip() if len(parts) > 1 else ""
    try:
        if command in {"/start", "/help"}:
            return HELP
        if command == "/dashboard":
            return format_dashboard(api_get("/api/dashboard", {"days": 14}))
        if command in {"/water", "/power", "/outages"}:
            params: dict[str, Any] = {"days": 14, "limit": 5}
            if command == "/water":
                params["kind"] = "water"
            elif command == "/power":
                params["kind"] = "power"
            if arg:
                params["q"] = arg
            heading = {"/water": "💧 停水／降壓", "/power": "⚡ 計畫性停電", "/outages": "📋 停水停電公告"}[command]
            return format_outages(api_get("/api/outages", params), heading)
        if command == "/address":
            if len(arg) < 2:
                return "用法：/address 桃園市八德區友聯街"
            data = api_get("/api/address-check", {"q": arg, "days": 14})
            warning = data.get("warning_zh") or "查無符合不代表沒有停水／停電。"
            return clip(format_outages(data, f"📍 地址查詢：{arg}") + f"\n\n{warning}")
        if command == "/contacts":
            return format_contacts(api_get("/api/contacts"))
        if command == "/subscribe":
            return subscribe(chat_id, arg, state)
        if command == "/unsubscribe":
            existed = state["subscriptions"].pop(str(chat_id), None) is not None
            save_state(state)
            return "已取消訂閱。" if existed else "目前沒有訂閱。"
        if command == "/subscriptions":
            sub = state["subscriptions"].get(str(chat_id))
            return f"目前訂閱：{sub.get('keyword') or '全部'}" if sub else "目前沒有訂閱。"
    except Exception as exc:  # keep bot alive; never echo token-bearing URLs
        return f"查詢失敗：{type(exc).__name__}。請確認本機平台已啟動（{API_BASE}）。"
    return HELP


class Telegram:
    def __init__(self, token: str):
        self.base = f"https://api.telegram.org/bot{token}"

    def call(self, method: str, payload: dict[str, Any]) -> dict[str, Any]:
        req = urllib.request.Request(
            f"{self.base}/{method}",
            data=json.dumps(payload).encode("utf-8"),
            headers={"Content-Type": "application/json"},
        )
        with urllib.request.urlopen(req, timeout=40) as resp:
            return json.loads(resp.read().decode("utf-8"))

    def send(self, chat_id: Any, text: str) -> None:
        self.call("sendMessage", {"chat_id": chat_id, "text": clip(text), "disable_web_page_preview": True})


def run_bot() -> int:
    token = os.environ.get("TELEGRAM_BOT_TOKEN", "")
    if not token:
        print("TELEGRAM_BOT_TOKEN is required", file=sys.stderr)
        return 2
    if not allowed_chat_ids():
        print("TELEGRAM_ALLOWED_CHAT_IDS is empty; only /id will answer", file=sys.stderr)
    tg = Telegram(token)
    state = load_state()
    offset = 0
    next_push = time.monotonic() + PUSH_INTERVAL_SECS
    while True:
        try:
            data = tg.call("getUpdates", {"offset": offset, "timeout": 5})
            for update in data.get("result", []):
                offset = max(offset, int(update.get("update_id", 0)) + 1)
                message = update.get("message") or {}
                chat_id = (message.get("chat") or {}).get("id")
                if chat_id is not None and message.get("text"):
                    tg.send(chat_id, handle_text(chat_id, message["text"], state))
            if time.monotonic() >= next_push:
                for chat_id, text in new_push_messages(state):
                    if is_authorized(chat_id):
                        tg.send(chat_id, text)
                next_push = time.monotonic() + PUSH_INTERVAL_SECS
        except KeyboardInterrupt:
            return 0
        except Exception as exc:
            print(f"polling error: {type(exc).__name__}", file=sys.stderr)
            time.sleep(5)


def self_test() -> int:
    os.environ["TELEGRAM_ALLOWED_CHAT_IDS"] = "123"
    state: dict[str, Any] = {"subscriptions": {}}
    assert "未授權" in handle_text(999, "/dashboard", state)
    assert "123" in handle_text(123, "/id", state)
    sample = {"total": 1, "outages": [{
        "id": "x1", "kind": "water", "category": "停水", "provider_name": "台灣自來水公司",
        "county": "桃園市", "district": "八德區", "start": "2026-12-26 09:00",
        "end": "2026-12-26 12:00", "area": "示範路", "reason": "管線施工", "contact": "1910",
    }]}
    text = format_outages(sample, "測試")
    assert "桃園市八德區" in text and "1910" in text
    assert "總計：3" in format_dashboard({"days": 14, "total": 3, "water": 1, "power": 2})
    print("self-test ok")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true", help="offline logic test")
    parser.add_argument("--dry-run", action="store_true", help="query local API and print, no Telegram")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    if args.dry_run:
        print(format_dashboard(api_get("/api/dashboard", {"days": 14})))
        print()
        print(format_outages(api_get("/api/outages", {"days": 14, "limit": 3}), "最新公告", limit=3))
        return 0
    return run_bot()


if __name__ == "__main__":
    raise SystemExit(main())
