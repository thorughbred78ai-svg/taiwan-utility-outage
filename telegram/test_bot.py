import os
import unittest
from unittest.mock import patch

os.environ["TELEGRAM_ALLOWED_CHAT_IDS"] = "123"
import bot


class BotTest(unittest.TestCase):
    def test_whitelist_and_id(self):
        state = {"subscriptions": {}}
        self.assertIn("未授權", bot.handle_text(999, "/water", state))
        self.assertIn("999", bot.handle_text(999, "/id", state))

    def test_format_outage(self):
        text = bot.format_outages({"total": 1, "outages": [{
            "kind": "power", "category": "計畫性工作停電", "provider_name": "台灣電力公司",
            "county": "桃園市", "district": "八德區", "contact": "1911",
        }]}, "停電")
        self.assertIn("桃園市八德區", text)
        self.assertIn("1911", text)

    def test_push_only_new(self):
        state = {"subscriptions": {"123": {"keyword": "桃園", "seen_ids": ["old"]}}}
        items = [
            {"id": "old", "kind": "water", "category": "停水"},
            {"id": "new", "kind": "power", "category": "停電", "county": "桃園市"},
        ]
        with patch.object(bot, "matching_outages", return_value=items), \
             patch.object(bot, "save_state"):
            messages = bot.new_push_messages(state)
        self.assertEqual(len(messages), 1)
        self.assertIn("新停水／停電公告", messages[0][1])
        self.assertEqual(state["subscriptions"]["123"]["seen_ids"], ["old", "new"])


if __name__ == "__main__":
    unittest.main()
