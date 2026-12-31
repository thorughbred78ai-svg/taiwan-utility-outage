// 台灣停水停電查詢平台 / Taiwan Utility Outage Platform
// Creator: HHHuang. License: MIT.
//
// 資料來源（2026-12-25 實測，免金鑰）：
//   - 台灣自來水公司「停水資訊」開放資料（data.gov.tw dataset 6050）
//     https://web.water.gov.tw/wateroffapi/openData/export/json
//     實測 200、9 筆進行中案件（停水/降壓、原因、影響戶數、廠所電話）。
//     開放資料以進行中案件為主，未含未來預定停水；預定停水請用官方
//     停水資訊查詢系統 https://web.water.gov.tw/wateroffmap/map 。
//   - 臺北自來水事業處「臺北市停水資訊(大臺北地區)」開放資料
//     （data.gov.tw dataset 128236）
//     https://webs.water.gov.taipei/apps/outage.asmx/outageOpenData
//     實測 200、28 筆（含未來預定、每日時段、官方地圖連結；無原因欄位）。
//   - 台灣電力公司計畫性工作停電公告：官方專區列 24 個區營業處公開公告頁
//     （service.taipower.com.tw/branch/<dXXX>/xcnotice），實測合計 3,308 筆
//     （含遠期日期），公開頁面免登入、免驗證碼，以 HTML 表格解析。
//     台電主站對非瀏覽器 User-Agent 回 403，故以一般瀏覽器 UA 讀取公開頁。
//   - 台電突發停電「停電查詢及通報系統」需以地址/電號逐戶查詢並輸入驗證碼，
//     本平台不串接、不繞過驗證碼、不假造即時停電資料，僅提供官方連結導向。
//
// 聯絡資訊（2026-12-25 於官方網站頁尾實測核對）：
//   台水 24 小時客服 1910（臺北市市話改撥 02-89780837，通話限制 5 分鐘）；
//   北水處 24 小時客服 (02)8733-5678；台電 24 小時客服 1911
//   （免付費，公共電話除外，通話時間限制 5 分鐘）。
//
// GIS 精度：官方開放資料/公告未提供影響範圍座標或圖形，本平台地圖標記
// 置於縣市中心附近（同縣市多筆以確定性偏移分散避免重疊），僅供縣市層級
// 瀏覽，絕非實際停水/停電範圍；實際範圍以官方公告文字與官方查詢為準。
// 地址查詢為文字比對：查無符合不代表沒有停水/停電。
//
// 上游抓取以系統 curl 子程序進行（與同系列專案一致）；快取 30 分鐘，
// 單一來源抓取失敗時保留該來源舊資料並標 stale/error，不把失敗講成無停水停電。

#[cfg(feature = "mimalloc")]
service_core::define_global_allocator!();

use axum::{
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::{Html, IntoResponse, Json, Response},
    routing::get,
    Router,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod ai_feature;
mod ai_status;
#[allow(dead_code)]
mod pmtiles;
const INDEX: &str = include_str!("index.html");
const CACHE_TTL_SECS: u64 = 1800;
const TAIWATER_JSON: &str = "https://web.water.gov.tw/wateroffapi/openData/export/json";
const TAIPEI_WATER_JSON: &str = "https://webs.water.gov.taipei/apps/outage.asmx/outageOpenData";
const TAIPOWER_INDEX: &str =
    "https://www.taipower.com.tw/2289/2406/2420/2421/11934/normalPost";
const BROWSER_UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0 Safari/537.36";

// ---------- types ----------

#[derive(Clone, Debug, Serialize)]
struct Outage {
    id: String,
    kind: String,    // water | power
    subtype: String, // outage | low_pressure | outage_and_low_pressure
    provider: String, // taiwater | taipei_water | taipower
    provider_name: String,
    unit: String, // 廠所 / 區營業處
    county: String,
    district: String,
    area: String,
    reason: String,
    category: String, // 計畫性 / 非計畫性 / 計畫性工作停電 / 未提供
    start: String,    // "2026-12-25 08:30" Taipei, may be empty
    end: String,
    date_text: String,
    time_text: String,
    daily_window: bool,
    households: Option<i64>,
    contact: String,
    url: String,
    lat: Option<f64>,
    lon: Option<f64>,
    geo_precision: String,
    #[serde(skip)]
    start_epoch: Option<i64>,
    #[serde(skip)]
    end_epoch: Option<i64>,
    #[serde(skip)]
    daily_start_min: Option<i64>,
    #[serde(skip)]
    daily_end_min: Option<i64>,
}

impl Outage {
    fn status(&self, now: i64) -> &'static str {
        match (self.start_epoch, self.end_epoch) {
            (Some(s), Some(e)) => {
                if now > e {
                    "ended"
                } else if now < s {
                    "upcoming"
                } else if self.daily_window {
                    // Multi-day daily window: ongoing only inside today's window.
                    let mins = ((now + 8 * 3600).rem_euclid(86400)) / 60;
                    match (self.daily_start_min, self.daily_end_min) {
                        (Some(a), Some(b)) if mins >= a && mins <= b => "ongoing",
                        _ => "upcoming",
                    }
                } else {
                    "ongoing"
                }
            }
            _ => "unknown",
        }
    }
    fn to_json(&self, now: i64) -> Value {
        let mut v = serde_json::to_value(self).unwrap_or(json!({}));
        v["status"] = json!(self.status(now));
        v
    }
}

#[derive(Clone, Debug, Serialize)]
struct SourceState {
    id: String,
    name_zh: String,
    name_en: String,
    connected: bool,
    status: String, // ok | stale | error | not_connected
    count: usize,
    fetched_at: String,
    note_zh: String,
    note_en: String,
    official_url: String,
    dataset_url: String,
}

#[derive(Clone)]
struct App {
    cache: Arc<Mutex<Option<(Instant, Vec<Outage>, Vec<SourceState>)>>>,
}

// ---------- time helpers (Asia/Taipei = UTC+8, no DST) ----------

fn now_epoch() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    tw_data_utils::days_from_civil(y, m as u32, d as u32)
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    { let (y, m, d) = tw_data_utils::civil_from_days(z); (y, m as i64, d as i64) }
}

fn taipei_epoch(y: i64, mo: i64, d: i64, h: i64, mi: i64) -> i64 {
    days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60 - 8 * 3600
}

fn fmt_taipei(epoch: i64) -> String {
    let t = epoch + 8 * 3600;
    let (y, mo, d) = civil_from_days(t.div_euclid(86400));
    let secs = t.rem_euclid(86400);
    format!(
        "{y:04}-{mo:02}-{d:02} {:02}:{:02}",
        secs / 3600,
        (secs % 3600) / 60
    )
}

/// Parse "2026-12-25 08:30:00" / "2026-12-25 08:30" as Taipei time.
fn parse_taipei(s: &str) -> Option<i64> {
    let s = s.trim();
    let date: Vec<i64> = s.get(0..10)?.split('-').filter_map(|x| x.parse().ok()).collect();
    let time: Vec<i64> = s
        .get(11..16)?
        .split(':')
        .filter_map(|x| x.parse().ok())
        .collect();
    if date.len() != 3 || time.len() != 2 {
        return None;
    }
    Some(taipei_epoch(date[0], date[1], date[2], time[0], time[1]))
}

// ---------- text helpers ----------

fn normalize(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '０'..='９' => char::from_u32(c as u32 - '０' as u32 + '0' as u32).unwrap(),
            'Ａ'..='Ｚ' => char::from_u32(c as u32 - 'Ａ' as u32 + 'A' as u32).unwrap(),
            'ａ'..='ｚ' => char::from_u32(c as u32 - 'ａ' as u32 + 'a' as u32).unwrap(),
            '台' => '臺',
            '－' | '—' => '-',
            _ => c,
        })
        .collect()
}

fn clean(s: &str, max: usize) -> String {
    normalize(s)
        .chars()
        .filter(|c| !c.is_control())
        .take(max)
        .collect::<String>()
        .trim()
        .to_string()
}

fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    let out = out
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn hash_id(s: &str) -> String {
    // FNV-1a, deterministic across runs (geo jitter + ids).
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

// ---------- county geo (county centres, approximate) ----------

const COUNTIES: &[(&str, f64, f64)] = &[
    ("基隆市", 25.1276, 121.7392),
    ("臺北市", 25.0330, 121.5654),
    ("新北市", 25.0169, 121.4628),
    ("桃園市", 24.9936, 121.3010),
    ("新竹市", 24.8138, 120.9675),
    ("新竹縣", 24.8387, 121.0177),
    ("苗栗縣", 24.5602, 120.8214),
    ("臺中市", 24.1372, 120.6869),
    ("彰化縣", 24.0809, 120.5383),
    ("南投縣", 23.9157, 120.6868),
    ("雲林縣", 23.7092, 120.4313),
    ("嘉義市", 23.4801, 120.4491),
    ("嘉義縣", 23.4590, 120.2930),
    ("臺南市", 22.9999, 120.2269),
    ("高雄市", 22.6273, 120.3014),
    ("屏東縣", 22.6727, 120.4878),
    ("宜蘭縣", 24.7596, 121.7532),
    ("花蓮縣", 23.9872, 121.6016),
    ("臺東縣", 22.7583, 121.1444),
    ("澎湖縣", 23.5711, 119.5793),
    ("金門縣", 24.4493, 118.3767),
    ("連江縣", 26.1605, 119.9517),
];

fn county_center(county: &str) -> Option<(f64, f64)> {
    let c = normalize(county);
    COUNTIES.iter().find(|(n, _, _)| *n == c).map(|(_, la, lo)| (*la, *lo))
}

/// Marker near county centre with deterministic jitter so same-county
/// records do not stack. Precision is county level only, never the
/// actual affected area.
fn geo_for(county: &str, seed: &str) -> (Option<f64>, Option<f64>, String) {
    match county_center(county) {
        Some((la, lo)) => {
            let h = u64::from_str_radix(&hash_id(seed)[..8], 16).unwrap_or(0);
            let dlat = ((h % 1000) as f64 / 1000.0 - 0.5) * 0.09;
            let dlon = (((h / 1000) % 1000) as f64 / 1000.0 - 0.5) * 0.09;
            (
                Some(la + dlat),
                Some(lo + dlon),
                "county_center_approx".into(),
            )
        }
        None => (None, None, "none".into()),
    }
}

/// Extract (county, district) from free text like "桃園市八德區友聯街52號".
fn extract_county_district(text: &str) -> (String, String) {
    let t = normalize(text);
    for (name, _, _) in COUNTIES {
        if let Some(pos) = t.find(name) {
            let rest = &t[pos + name.len()..];
            let district = extract_district(rest);
            return (name.to_string(), district);
        }
    }
    (String::new(), String::new())
}

fn extract_district(rest: &str) -> String {
    // District/township names: 1-4 chars ending in 區/鄉/鎮/市, but stop
    // before road markers. Take shortest plausible ending.
    let chars: Vec<char> = rest.chars().collect();
    for i in 1..=4.min(chars.len()) {
        let c = chars[i - 1];
        if matches!(c, '區' | '鄉' | '鎮') && i >= 2 {
            return chars[..i].iter().collect();
        }
        if c == '市' && i >= 2 && i <= 3 {
            return chars[..i].iter().collect();
        }
        if matches!(c, '路' | '街' | '里' | '村' | '段' | '號' | '、' | '，' | ',' | '/') {
            break;
        }
    }
    String::new()
}

// ---------- upstream fetch (curl subprocess, cached) ----------

async fn curl_text(url: &str) -> Result<String, String> {
    let out = tokio::process::Command::new("curl")
        .args(["-sL", "-m", "25", "-A", BROWSER_UA, url])
        .output()
        .await
        .map_err(|e| format!("curl spawn failed: {e}"))?;
    if out.stdout.is_empty() {
        return Err(format!(
            "upstream empty response (curl exit {:?})",
            out.status.code()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

// ---------- Taiwan Water (台水) open data ----------

fn tw_str(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::String(s)) => {
            let s = s.trim();
            if s == "null" || s == "[]" {
                String::new()
            } else {
                s.trim_matches(|c| c == '[' || c == ']').trim().to_string()
            }
        }
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn parse_taiwater(body: &str) -> Result<Vec<Outage>, String> {
    let arr: Vec<Value> =
        serde_json::from_str(body).map_err(|e| format!("taiwater json parse: {e}"))?;
    let mut out = Vec::new();
    for v in &arr {
        let case_id = tw_str(v, "案件編號");
        if case_id.is_empty() {
            continue;
        }
        let county = normalize(&tw_str(v, "影響縣市"));
        let district = tw_str(v, "影響行政區");
        let water_area = tw_str(v, "停水地區");
        let low_area = tw_str(v, "降壓地區");
        let water_reason = tw_str(v, "停水原因");
        let low_reason = tw_str(v, "降壓原因");
        let (subtype, area, reason) = match (water_area.is_empty(), low_area.is_empty()) {
            (false, true) => ("outage", water_area, water_reason),
            (true, false) => ("low_pressure", low_area, low_reason),
            (false, false) => (
                "outage_and_low_pressure",
                format!("停水：{water_area} 降壓：{low_area}"),
                [water_reason, low_reason]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("；"),
            ),
            (true, true) => ("outage", String::new(), water_reason),
        };
        let start_raw = tw_str(v, "案件日期時間");
        let end_raw = tw_str(v, "恢復日期時間");
        let start_epoch = parse_taipei(&start_raw);
        let end_epoch = parse_taipei(&end_raw);
        let contact_raw = tw_str(v, "連絡電話");
        let unit = tw_str(v, "場所");
        let (lat, lon, geo_precision) = geo_for(&county, &case_id);
        out.push(Outage {
            id: format!("taiwater-{case_id}"),
            kind: "water".into(),
            subtype: subtype.into(),
            provider: "taiwater".into(),
            provider_name: "台灣自來水公司".into(),
            unit: if unit.is_empty() { tw_str(v, "區處") } else { unit },
            county,
            district,
            area: clean(&area, 4000),
            reason: clean(&reason, 2000),
            category: {
                let c = tw_str(v, "案件類型");
                if c.is_empty() { "未提供".into() } else { c }
            },
            start: start_epoch.map(fmt_taipei).unwrap_or_default(),
            end: end_epoch.map(fmt_taipei).unwrap_or_default(),
            date_text: String::new(),
            time_text: String::new(),
            daily_window: false,
            households: tw_str(v, "影響戶數").parse::<i64>().ok().filter(|n| *n > 0),
            contact: if contact_raw.is_empty() {
                "1910".into()
            } else {
                contact_raw
            },
            url: format!("https://web.water.gov.tw/wateroffmap/map/view/{case_id}"),
            lat,
            lon,
            geo_precision,
            start_epoch,
            end_epoch,
            daily_start_min: None,
            daily_end_min: None,
        });
    }
    Ok(out)
}

// ---------- Taipei Water (北水處) open data ----------

/// "115年12月29日~116年01月03日" -> (start_epoch_date, end_epoch_date) at 00:00 Taipei.
fn parse_roc_range(s: &str) -> Option<(i64, i64, i64, i64, i64, i64)> {
    let nums: Vec<i64> = s
        .split(|c: char| !c.is_ascii_digit())
        .filter(|x| !x.is_empty())
        .filter_map(|x| x.parse().ok())
        .collect();
    if nums.len() < 6 {
        return None;
    }
    // ROC year + 1911 = Gregorian year.
    Some((
        nums[0] + 1911,
        nums[1],
        nums[2],
        nums[3] + 1911,
        nums[4],
        nums[5],
    ))
}

fn parse_hhmm(s: &str) -> Option<i64> {
    let p: Vec<i64> = s.trim().split(':').filter_map(|x| x.parse().ok()).collect();
    if p.len() == 2 {
        Some(p[0] * 60 + p[1])
    } else {
        None
    }
}

fn parse_taipei_water(body: &str) -> Result<Vec<Outage>, String> {
    let arr: Vec<Value> =
        serde_json::from_str(body).map_err(|e| format!("taipei water json parse: {e}"))?;
    let mut out = Vec::new();
    for v in &arr {
        let no = tw_str(v, "SW_No");
        if no.is_empty() {
            continue;
        }
        let area = clean(&tw_str(v, "SW_Area"), 2000);
        let (county, district) = extract_county_district(&area);
        let date_text = tw_str(v, "Date");
        let time_text = tw_str(v, "Time");
        let (mut start_epoch, mut end_epoch) = (None, None);
        let (mut ds, mut de) = (None, None);
        if let Some((y1, m1, d1, y2, m2, d2)) = parse_roc_range(&date_text) {
            let times: Vec<&str> = time_text.split('~').collect();
            if times.len() == 2 {
                ds = parse_hhmm(times[0]);
                de = parse_hhmm(times[1]);
                if let (Some(a), Some(b)) = (ds, de) {
                    start_epoch = Some(taipei_epoch(y1, m1, d1, a / 60, a % 60));
                    end_epoch = Some(taipei_epoch(y2, m2, d2, b / 60, b % 60));
                }
            }
        }
        let daily = match (start_epoch, end_epoch) {
            (Some(s), Some(e)) => e - s > 86400,
            _ => false,
        };
        let subtype = if area.contains("水壓下降") || area.contains("降壓") {
            "low_pressure"
        } else {
            "outage"
        };
        let map_url = tw_str(v, "MapUrl");
        let (lat, lon, geo_precision) = geo_for(&county, &no);
        out.push(Outage {
            id: format!("taipei-water-{no}"),
            kind: "water".into(),
            subtype: subtype.into(),
            provider: "taipei_water".into(),
            provider_name: "臺北自來水事業處".into(),
            unit: String::new(),
            county,
            district,
            area,
            reason: String::new(), // open data has no reason field; UI says so honestly
            category: "未提供".into(),
            start: start_epoch.map(fmt_taipei).unwrap_or_default(),
            end: end_epoch.map(fmt_taipei).unwrap_or_default(),
            date_text,
            time_text,
            daily_window: daily,
            households: None,
            contact: "(02)8733-5678".into(),
            url: if map_url.starts_with("https://") {
                map_url
            } else {
                "https://www.water.gov.taipei/".into()
            },
            lat,
            lon,
            geo_precision,
            start_epoch,
            end_epoch,
            daily_start_min: ds,
            daily_end_min: de,
        });
    }
    Ok(out)
}

// ---------- Taipower (台電) planned outage branch pages ----------

struct Branch {
    code: &'static str,
    name: &'static str,
    county: &'static str,
    xsmsid: &'static str, // fallback if index discovery fails (2026-12-25)
}

const BRANCHES: &[Branch] = &[
    Branch { code: "d101", name: "基隆區處", county: "基隆市", xsmsid: "0M242581316312033070" },
    Branch { code: "d102", name: "北市區處", county: "臺北市", xsmsid: "0M242581312773778160" },
    Branch { code: "d115", name: "北南區處", county: "新北市", xsmsid: "0M242581317718023029" },
    Branch { code: "d116", name: "北北區處", county: "新北市", xsmsid: "0M242581312941137933" },
    Branch { code: "d117", name: "北西區處", county: "新北市", xsmsid: "0M242581310300276906" },
    Branch { code: "d103", name: "桃園區處", county: "桃園市", xsmsid: "0M242581312675626779" },
    Branch { code: "d104", name: "新竹區處", county: "新竹市", xsmsid: "0M242581313964252236" },
    Branch { code: "d122", name: "苗栗區處", county: "苗栗縣", xsmsid: "0M242581315483543322" },
    Branch { code: "d105", name: "台中區處", county: "臺中市", xsmsid: "0M242581317628413301" },
    Branch { code: "d118", name: "南投區處", county: "南投縣", xsmsid: "0M242581317452513865" },
    Branch { code: "d106", name: "彰化區處", county: "彰化縣", xsmsid: "0M242581314418510444" },
    Branch { code: "d120", name: "雲林區處", county: "雲林縣", xsmsid: "0M242581310910082112" },
    Branch { code: "d107", name: "嘉義區處", county: "嘉義市", xsmsid: "0M242581317006659586" },
    Branch { code: "d121", name: "新營區處", county: "臺南市", xsmsid: "0M242581311631230866" },
    Branch { code: "d108", name: "台南區處", county: "臺南市", xsmsid: "0M242581311248677644" },
    Branch { code: "d109", name: "高雄區處", county: "高雄市", xsmsid: "0M242581310382588530" },
    Branch { code: "d119", name: "鳳山區處", county: "高雄市", xsmsid: "0M242581312415567180" },
    Branch { code: "d110", name: "屏東區處", county: "屏東縣", xsmsid: "0M242581319136855888" },
    Branch { code: "d111", name: "台東區處", county: "臺東縣", xsmsid: "0M242581313752905496" },
    Branch { code: "d112", name: "花蓮區處", county: "花蓮縣", xsmsid: "0M242581312305799678" },
    Branch { code: "d113", name: "宜蘭區處", county: "宜蘭縣", xsmsid: "0M242581316816175510" },
    Branch { code: "d114", name: "澎湖區處", county: "澎湖縣", xsmsid: "0M242581315569736204" },
    Branch { code: "d123", name: "金門區處", county: "金門縣", xsmsid: "0M242581316172686774" },
    Branch { code: "d124", name: "馬祖區處", county: "連江縣", xsmsid: "0M242581313368873957" },
];

fn branch_url(code: &str, xsmsid: &str) -> String {
    format!("https://service.taipower.com.tw/branch/{code}/xcnotice?xsmsid={xsmsid}")
}

/// Discover current xsmsid per branch from the official index page.
fn parse_branch_index(html: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut rest = html;
    while let Some(pos) = rest.find("/xcnotice?xsmsid=") {
        let before = &rest[..pos];
        if let Some(bpos) = before.rfind("branch/") {
            let code = &before[bpos + 7..];
            if code.len() == 4 && code.starts_with('d') {
                let after = &rest[pos + 17..];
                let id: String = after.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
                if !id.is_empty() {
                    map.insert(code.to_string(), id);
                }
            }
        }
        rest = &rest[pos + 17..];
    }
    map
}

/// "自 0 時 0 分至 3 時 0 分" -> (start_min, end_min)
fn parse_power_time(s: &str) -> Option<(i64, i64)> {
    let nums: Vec<i64> = normalize(s)
        .split(|c: char| !c.is_ascii_digit())
        .filter(|x| !x.is_empty())
        .filter_map(|x| x.parse().ok())
        .collect();
    if nums.len() >= 4 {
        Some((nums[0] * 60 + nums[1], nums[2] * 60 + nums[3]))
    } else {
        None
    }
}

fn parse_taipower_branch(html: &str, branch: &Branch, url: &str) -> Vec<Outage> {
    let mut out = Vec::new();
    // Split by date anchors: <a name="20261224"></a> ... table rows ...
    let mut rest = html;
    loop {
        let Some(pos) = rest.find("<a name=\"20") else { break };
        let after = &rest[pos + 9..];
        let date_str: String = after.chars().take(8).collect();
        if date_str.len() != 8 || !date_str.chars().all(|c| c.is_ascii_digit()) {
            rest = after;
            continue;
        }
        let y: i64 = date_str[0..4].parse().unwrap_or(0);
        let mo: i64 = date_str[4..6].parse().unwrap_or(0);
        let d: i64 = date_str[6..8].parse().unwrap_or(0);
        // Chunk until next date anchor.
        let chunk_end = after[8..].find("<a name=\"20").map(|p| p + 8).unwrap_or(after.len());
        let chunk = &after[..chunk_end];
        let mut rows = chunk;
        loop {
            let Some(tp) = rows.find("<td class=\"time\">") else { break };
            let tstart = tp + 17;
            let Some(tend) = rows[tstart..].find("</td>") else { break };
            let time_text = strip_tags(&rows[tstart..tstart + tend]);
            let after_time = &rows[tstart + tend..];
            let Some(np) = after_time.find("<td class=\"note\">") else { break };
            let nstart = np + 17;
            let Some(nend) = after_time[nstart..].find("</td>") else { break };
            let note_html = &after_time[nstart..nstart + nend];
            rows = &after_time[nstart + nend..];

            // Note: "H25011(新增設線路施工)<br>桃園市八德區..."
            let (head, area_html) = match note_html.find("<br") {
                Some(bp) => {
                    let gt = note_html[bp..].find('>').map(|g| bp + g + 1).unwrap_or(bp);
                    (&note_html[..bp], &note_html[gt..])
                }
                None => ("", note_html),
            };
            let head_text = clean(&strip_tags(head), 200);
            let area = clean(&strip_tags(area_html), 6000);
            if area.is_empty() {
                continue;
            }
            // Reason inside parentheses of head, e.g. H25011(新增設線路施工)
            let reason = match (head_text.find('('), head_text.find(')')) {
                (Some(a), Some(b)) if b > a => head_text[a + 1..b].to_string(),
                _ => match (head_text.find('（'), head_text.find('）')) {
                    (Some(a), Some(b)) if b > a => {
                        head_text[a + '（'.len_utf8()..b].to_string()
                    }
                    _ => head_text.clone(),
                },
            };
            let work_code: String = head_text
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect();
            let (start_epoch, end_epoch) = match parse_power_time(&time_text) {
                Some((a, b)) => {
                    let s = taipei_epoch(y, mo, d, a / 60, a % 60);
                    let mut e = taipei_epoch(y, mo, d, b / 60, b % 60);
                    if e <= s {
                        e += 86400; // crosses midnight
                    }
                    (Some(s), Some(e))
                }
                None => (None, None),
            };
            let (mut county, mut district) = extract_county_district(&area);
            if county.is_empty() {
                county = branch.county.to_string();
                district = String::new();
            }
            let seed = format!("{}-{date_str}-{time_text}-{area}", branch.code);
            let id = format!(
                "taipower-{}-{date_str}-{}-{}",
                branch.code,
                if work_code.is_empty() { "work".into() } else { work_code.clone() },
                &hash_id(&seed)[..8]
            );
            let (lat, lon, geo_precision) = geo_for(&county, &id);
            out.push(Outage {
                id,
                kind: "power".into(),
                subtype: "outage".into(),
                provider: "taipower".into(),
                provider_name: "台灣電力公司".into(),
                unit: branch.name.into(),
                county,
                district,
                area,
                reason: clean(&reason, 500),
                category: "計畫性工作停電".into(),
                start: start_epoch.map(fmt_taipei).unwrap_or_default(),
                end: end_epoch.map(fmt_taipei).unwrap_or_default(),
                date_text: format!("{y:04}-{mo:02}-{d:02}"),
                time_text: clean(&time_text, 100),
                daily_window: false,
                households: None,
                contact: "1911".into(),
                url: url.to_string(),
                lat,
                lon,
                geo_precision,
                start_epoch,
                end_epoch,
                daily_start_min: None,
                daily_end_min: None,
            });
        }
        rest = &after[chunk_end.min(after.len())..];
        if rest.is_empty() {
            break;
        }
    }
    out
}

// ---------- refresh / cache ----------

fn source_templates() -> Vec<SourceState> {
    vec![
        SourceState {
            id: "taiwater".into(),
            name_zh: "台灣自來水公司停水資訊開放資料".into(),
            name_en: "Taiwan Water Corporation water-outage open data".into(),
            connected: true,
            status: "error".into(),
            count: 0,
            fetched_at: String::new(),
            note_zh: "data.gov.tw 資料集 6050，免金鑰；以進行中停水/降壓案件為主，未含未來預定停水，預定停水請用官方停水資訊查詢系統。".into(),
            note_en: "data.gov.tw dataset 6050, no key required; mainly ongoing outage/low-pressure cases and does not include future planned outages - use the official inquiry system for those.".into(),
            official_url: "https://web.water.gov.tw/wateroffmap/map".into(),
            dataset_url: "https://data.gov.tw/dataset/6050".into(),
        },
        SourceState {
            id: "taipei_water".into(),
            name_zh: "臺北自來水事業處停水資訊開放資料".into(),
            name_en: "Taipei Water Department outage open data".into(),
            connected: true,
            status: "error".into(),
            count: 0,
            fetched_at: String::new(),
            note_zh: "data.gov.tw 資料集 128236，免金鑰；含未來預定與每日時段，開放資料無原因欄位，詳情見每筆官方地圖連結。".into(),
            note_en: "data.gov.tw dataset 128236, no key required; includes future planned outages with daily time windows. The open data has no reason field - see each official map link.".into(),
            official_url: "https://www.water.gov.taipei/".into(),
            dataset_url: "https://data.gov.tw/dataset/128236".into(),
        },
        SourceState {
            id: "taipower_planned".into(),
            name_zh: "台電計畫性工作停電公告（24 區營業處）".into(),
            name_en: "Taipower planned work outage notices (24 district offices)".into(),
            connected: true,
            status: "error".into(),
            count: 0,
            fetched_at: String::new(),
            note_zh: "官方專區公開公告頁，免登入、免驗證碼；含遠期日期，預設僅顯示近 14 天。計畫性工作停電非電源不足限電。".into(),
            note_en: "Public official notice pages, no login or captcha; includes far-future dates, shown for the next 14 days by default. Planned work outages are not power-shortage rationing.".into(),
            official_url: TAIPOWER_INDEX.into(),
            dataset_url: String::new(),
        },
        SourceState {
            id: "taipower_sudden".into(),
            name_zh: "台電突發停電查詢及通報系統".into(),
            name_en: "Taipower sudden-outage lookup and reporting system".into(),
            connected: false,
            status: "not_connected".into(),
            count: 0,
            fetched_at: String::new(),
            note_zh: "需以地址/電號逐戶查詢並輸入驗證碼，本平台未串接、不繞過驗證碼、不假造即時停電資料；突發停電請至官方系統查詢/通報或撥 1911。".into(),
            note_en: "Requires per-address/account lookup with a captcha. Not connected here; no captcha bypass and no fabricated realtime data. Use the official system or call 1911 for sudden outages.".into(),
            official_url: "https://service.taipower.com.tw/nds/".into(),
            dataset_url: String::new(),
        },
    ]
}

async fn fetch_taipower() -> Result<Vec<Outage>, String> {
    // Discover branch links; fall back to known ids if index is unavailable.
    let discovered = match curl_text(TAIPOWER_INDEX).await {
        Ok(html) => parse_branch_index(&html),
        Err(_) => HashMap::new(),
    };
    let mut all = Vec::new();
    let mut ok_branches = 0usize;
    // Fetch in chunks of 6; higher parallelism gets some branch pages
    // rate-limited (observed 2026-12-25), so each branch also retries.
    for chunk in BRANCHES.chunks(6) {
        let mut handles = Vec::new();
        for b in chunk {
            let xsmsid = discovered
                .get(b.code)
                .cloned()
                .unwrap_or_else(|| b.xsmsid.to_string());
            let url = branch_url(b.code, &xsmsid);
            let code = b.code;
            handles.push(tokio::spawn(async move {
                let mut body = curl_text(&url).await;
                for _ in 0..2 {
                    let good = matches!(&body, Ok(b) if b.contains("計畫性工作停電"));
                    if good {
                        break;
                    }
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    body = curl_text(&url).await;
                }
                (code, url, body)
            }));
        }
        for h in handles {
            if let Ok((code, url, Ok(body))) = h.await {
                if let Some(branch) = BRANCHES.iter().find(|b| b.code == code) {
                    let rows = parse_taipower_branch(&body, branch, &url);
                    // A branch page with zero rows can be legitimate (e.g. Matsu).
                    if body.contains("計畫性工作停電") {
                        ok_branches += 1;
                    }
                    all.extend(rows);
                }
            }
        }
    }
    if ok_branches < 20 {
        // Too many branch pages missing: treat as fetch failure so the
        // previous cache is kept instead of silently dropping districts.
        return Err(format!(
            "only {ok_branches}/24 taipower branch pages fetched"
        ));
    }
    // Dedup identical work notices republished across branches.
    let mut seen = HashSet::new();
    all.retain(|o| {
        seen.insert(format!(
            "{}|{}|{}|{}",
            o.date_text, o.time_text, o.reason, o.area
        ))
    });
    Ok(all)
}

async fn refresh(app: &App) -> (Vec<Outage>, Vec<SourceState>, bool) {
    {
        let cache = app.cache.lock().unwrap();
        if let Some((at, outages, sources)) = &*cache {
            if at.elapsed().as_secs() < CACHE_TTL_SECS {
                return (outages.clone(), sources.clone(), false);
            }
        }
    }
    let old: Option<(Vec<Outage>, Vec<SourceState>)> = {
        let cache = app.cache.lock().unwrap();
        cache.as_ref().map(|(_, o, s)| (o.clone(), s.clone()))
    };
    let (tw, tp, power) = tokio::join!(
        async {
            match curl_text(TAIWATER_JSON).await {
                Ok(b) => parse_taiwater(&b),
                Err(e) => Err(e),
            }
        },
        async {
            match curl_text(TAIPEI_WATER_JSON).await {
                Ok(b) => parse_taipei_water(&b),
                Err(e) => Err(e),
            }
        },
        fetch_taipower()
    );
    let fetched_at = fmt_taipei(now_epoch());
    let mut sources = source_templates();
    let mut outages: Vec<Outage> = Vec::new();
    let results: [(&str, Result<Vec<Outage>, String>); 3] = [
        ("taiwater", tw),
        ("taipei_water", tp),
        ("taipower_planned", power),
    ];
    for (sid, res) in results {
        let provider = if sid == "taipower_planned" { "taipower" } else { sid };
        let st = sources.iter_mut().find(|s| s.id == sid).unwrap();
        match res {
            Ok(rows) => {
                st.status = "ok".into();
                st.count = rows.len();
                st.fetched_at = fetched_at.clone();
                outages.extend(rows);
            }
            Err(e) => {
                // Keep previous records for this provider; never present a
                // fetch failure as "no outage".
                let kept: Vec<Outage> = old
                    .as_ref()
                    .map(|(o, _)| {
                        o.iter()
                            .filter(|x| x.provider == provider)
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default();
                st.count = kept.len();
                st.status = if kept.is_empty() { "error".into() } else { "stale".into() };
                st.note_zh = format!("{}（本次抓取失敗：{e}）", st.note_zh);
                st.note_en = format!("{} (latest fetch failed: {e})", st.note_en);
                outages.extend(kept);
            }
        }
    }
    outages.sort_by(|a, b| {
        a.start_epoch
            .unwrap_or(i64::MAX)
            .cmp(&b.start_epoch.unwrap_or(i64::MAX))
    });
    *app.cache.lock().unwrap() = Some((Instant::now(), outages.clone(), sources.clone()));
    (outages, sources, true)
}

// ---------- filtering ----------

#[derive(Clone, Default)]
struct Filter {
    kind: String,
    provider: String,
    county: String,
    district: String,
    q: String,
    status: String,
    days: i64, // window: ended within past 1 day .. now+days; 0 = all
    limit: usize,
}

fn parse_filter(q: &HashMap<String, String>) -> Filter {
    Filter {
        kind: q.get("kind").cloned().unwrap_or_default(),
        provider: q.get("provider").cloned().unwrap_or_default(),
        county: normalize(q.get("county").map(|s| s.as_str()).unwrap_or("")),
        district: normalize(q.get("district").map(|s| s.as_str()).unwrap_or("")),
        q: normalize(q.get("q").map(|s| s.as_str()).unwrap_or("")),
        status: q.get("status").cloned().unwrap_or_default(),
        days: q
            .get("days")
            .and_then(|v| v.parse().ok())
            .unwrap_or(14)
            .clamp(0, 365),
        limit: q
            .get("limit")
            .and_then(|v| v.parse().ok())
            .unwrap_or(200)
            .clamp(1, 5000),
    }
}

fn matches(o: &Outage, f: &Filter, now: i64) -> bool {
    if !f.kind.is_empty() && o.kind != f.kind {
        return false;
    }
    if !f.provider.is_empty() && o.provider != f.provider {
        return false;
    }
    if !f.county.is_empty() && normalize(&o.county) != f.county {
        return false;
    }
    if !f.district.is_empty()
        && !normalize(&o.district).contains(&f.district)
        && !normalize(&o.area).contains(&f.district)
    {
        return false;
    }
    if !f.status.is_empty() && o.status(now) != f.status {
        return false;
    }
    if f.days > 0 {
        // Keep ongoing/upcoming within window plus those ended in past day.
        if let Some(e) = o.end_epoch {
            if e < now - 86400 {
                return false;
            }
        }
        if let Some(s) = o.start_epoch {
            if s > now + f.days * 86400 {
                return false;
            }
        }
    }
    if !f.q.is_empty() {
        let hay = normalize(&format!(
            "{} {} {} {} {} {} {}",
            o.county, o.district, o.area, o.reason, o.unit, o.provider_name, o.id
        ));
        if !hay.contains(&f.q) {
            return false;
        }
    }
    true
}

fn err_json(status: StatusCode, msg: &str) -> Response {
    (status, Json(json!({ "error": msg }))).into_response()
}

fn csv_escape(s: &str) -> String {
    tw_data_utils::csv_escape_formula_guard(s, true)
}

// ---------- handlers ----------

async fn health() -> Response {
    Json(json!({
        "status": "ok",
        "service": "taiwan-utility-outage",
        "version": env!("CARGO_PKG_VERSION"),
    }))
    .into_response()
}

async fn sources_api(State(app): State<App>) -> Response {
    let (_, sources, _) = refresh(&app).await;
    Json(json!({ "sources": sources, "cache_ttl_secs": CACHE_TTL_SECS })).into_response()
}

async fn dashboard(
    State(app): State<App>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let (outages, sources, _) = refresh(&app).await;
    let now = now_epoch();
    let mut f = parse_filter(&q);
    f.limit = usize::MAX;
    let rows: Vec<&Outage> = outages.iter().filter(|o| matches(o, &f, now)).collect();
    let mut by_county: HashMap<String, usize> = HashMap::new();
    let mut by_provider: HashMap<String, usize> = HashMap::new();
    let (mut water, mut power, mut ongoing, mut upcoming, mut next24) = (0, 0, 0, 0, 0);
    for o in &rows {
        match o.kind.as_str() {
            "water" => water += 1,
            "power" => power += 1,
            _ => {}
        }
        match o.status(now) {
            "ongoing" => ongoing += 1,
            "upcoming" => upcoming += 1,
            _ => {}
        }
        if let Some(s) = o.start_epoch {
            if s >= now && s <= now + 86400 {
                next24 += 1;
            }
        }
        if !o.county.is_empty() {
            *by_county.entry(o.county.clone()).or_default() += 1;
        }
        *by_provider.entry(o.provider.clone()).or_default() += 1;
    }
    let mut counties: Vec<Value> = by_county
        .into_iter()
        .map(|(county, count)| json!({ "county": county, "count": count }))
        .collect();
    counties.sort_by(|a, b| b["count"].as_u64().cmp(&a["count"].as_u64()));
    Json(json!({
        "generated_at": fmt_taipei(now),
        "days": f.days,
        "total": rows.len(),
        "water": water,
        "power": power,
        "ongoing": ongoing,
        "upcoming": upcoming,
        "starting_next_24h": next24,
        "counties_affected": counties.len(),
        "by_county": counties,
        "by_provider": by_provider,
        "sources": sources,
        "disclaimer_zh": "非官方發布；查無符合不代表沒有停水/停電，實際範圍與時間以官方公告為準。",
        "disclaimer_en": "Not an official release; no match does not mean there is no outage. Official notices prevail.",
    }))
    .into_response()
}

async fn outages_api(
    State(app): State<App>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let (outages, _, _) = refresh(&app).await;
    let now = now_epoch();
    let f = parse_filter(&q);
    let mut rows: Vec<&Outage> = outages.iter().filter(|o| matches(o, &f, now)).collect();
    // Ongoing first, then upcoming, ended last; chronological within group.
    let rank = |o: &Outage| match o.status(now) {
        "ongoing" => 0,
        "upcoming" => 1,
        "unknown" => 2,
        _ => 3,
    };
    rows.sort_by(|a, b| {
        rank(a).cmp(&rank(b)).then(
            a.start_epoch
                .unwrap_or(i64::MAX)
                .cmp(&b.start_epoch.unwrap_or(i64::MAX)),
        )
    });
    let total = rows.len();
    let page: Vec<Value> = rows.iter().take(f.limit).map(|o| o.to_json(now)).collect();
    Json(json!({
        "generated_at": fmt_taipei(now),
        "total": total,
        "returned": page.len(),
        "outages": page,
    }))
    .into_response()
}

async fn outages_geojson(
    State(app): State<App>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let (outages, _, _) = refresh(&app).await;
    let now = now_epoch();
    let mut f = parse_filter(&q);
    if !q.contains_key("limit") {
        f.limit = 5000;
    }
    let features: Vec<Value> = outages
        .iter()
        .filter(|o| matches(o, &f, now))
        .filter(|o| o.lat.is_some() && o.lon.is_some())
        .take(f.limit)
        .map(|o| {
            json!({
                "type": "Feature",
                "geometry": { "type": "Point", "coordinates": [o.lon, o.lat] },
                "properties": o.to_json(now),
            })
        })
        .collect();
    Json(json!({
        "type": "FeatureCollection",
        "geo_precision_note": "county_center_approx: markers are near county centres, not actual affected areas",
        "features": features,
    }))
    .into_response()
}

async fn outage_detail(State(app): State<App>, Path(id): Path<String>) -> Response {
    let (outages, _, _) = refresh(&app).await;
    let now = now_epoch();
    match outages.iter().find(|o| o.id == id) {
        Some(o) => Json(o.to_json(now)).into_response(),
        None => err_json(StatusCode::NOT_FOUND, "outage not found"),
    }
}

/// Address / keyword check: text matching only. No match != no outage.
async fn address_check(
    State(app): State<App>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let raw = q.get("q").cloned().unwrap_or_default();
    let query = normalize(raw.trim());
    if query.chars().count() < 2 {
        return err_json(StatusCode::BAD_REQUEST, "q must be at least 2 characters");
    }
    let (outages, _, _) = refresh(&app).await;
    let now = now_epoch();
    let mut f = parse_filter(&q);
    f.q = String::new();
    f.limit = 5000;
    let (q_county, q_district) = extract_county_district(&query);
    // Road keyword: text after county/district up to 路/街/大道 inclusive.
    let mut keyword = query.clone();
    if !q_county.is_empty() {
        keyword = keyword.replace(&q_county, "");
    }
    if !q_district.is_empty() {
        keyword = keyword.replace(&q_district, "");
    }
    let keyword: String = keyword
        .chars()
        .take_while(|c| !c.is_ascii_digit())
        .collect::<String>()
        .trim()
        .to_string();
    let mut scored: Vec<(i64, &Outage)> = Vec::new();
    for o in outages.iter().filter(|o| matches(o, &f, now)) {
        let hay = normalize(&format!("{} {} {}", o.county, o.district, o.area));
        let mut score = 0i64;
        if hay.contains(&query) {
            score += 100;
        }
        if keyword.chars().count() >= 2 && hay.contains(&keyword) {
            score += 50;
        }
        if !q_district.is_empty() && hay.contains(&q_district) {
            score += 20;
        }
        if !q_county.is_empty() && normalize(&o.county) == q_county {
            score += 5;
        }
        // With a road keyword, require the keyword itself to match;
        // district-only matches would be misleading. Without a keyword,
        // district-level evidence is enough. County alone never counts.
        let keyword_ok = keyword.chars().count() < 2 || hay.contains(&keyword);
        // Same road names exist in many counties: when the query names a
        // county, other counties are not "possibly related".
        let county_ok = q_county.is_empty() || normalize(&o.county) == q_county;
        if score >= 20 && keyword_ok && county_ok {
            scored.push((score, o));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    let matches_json: Vec<Value> = scored
        .iter()
        .take(50)
        .map(|(score, o)| {
            let mut v = o.to_json(now);
            v["match_score"] = json!(score);
            v
        })
        .collect();
    Json(json!({
        "query": raw,
        "interpreted": { "county": q_county, "district": q_district, "keyword": keyword },
        "total_matches": scored.len(),
        "matches": matches_json,
        "warning_zh": "文字比對結果：查無符合不代表沒有停水/停電。台水開放資料未含未來預定停水；台電突發停電需至官方系統以地址/電號查詢。請再以官方查詢確認。",
        "warning_en": "Text matching only: no match does not mean there is no outage. Taiwan Water open data excludes future planned outages, and sudden Taipower outages require the official per-address lookup. Please confirm with the official channels.",
        "official_guidance": [
            { "provider": "taiwater", "name_zh": "台灣自來水公司停水資訊查詢系統", "name_en": "Taiwan Water outage inquiry system", "url": "https://web.water.gov.tw/wateroffmap/map", "contact": "1910" },
            { "provider": "taipei_water", "name_zh": "臺北自來水事業處（停水查詢/無水）", "name_en": "Taipei Water Department outage inquiry", "url": "https://www.water.gov.taipei/", "contact": "(02)8733-5678" },
            { "provider": "taipower", "name_zh": "台電停電查詢及通報系統（地址/電號）", "name_en": "Taipower outage lookup and reporting (address/account)", "url": "https://service.taipower.com.tw/nds/", "contact": "1911" },
            { "provider": "taipower_planned", "name_zh": "台電計畫性工作停電專區", "name_en": "Taipower planned work outage notices", "url": TAIPOWER_INDEX, "contact": "1911" }
        ]
    }))
    .into_response()
}

async fn contacts_api() -> Response {
    Json(json!({
        "verified_at": "2026-12-25",
        "contacts": [
            {
                "provider": "taiwater",
                "name_zh": "台灣自來水公司",
                "name_en": "Taiwan Water Corporation",
                "hotline": "1910",
                "note_zh": "24 小時客服專線；臺北市市話請改撥 02-89780837，通話限制五分鐘。供水轄區未包含臺北市及新北市永和、新店全部、汐止、中和、三重部分地區。",
                "note_en": "24-hour hotline; from a Taipei landline dial 02-89780837 instead (5-minute call limit). Service area excludes Taipei City and parts of New Taipei.",
                "url": "https://web.water.gov.tw/wateroffmap/map"
            },
            {
                "provider": "taipei_water",
                "name_zh": "臺北自來水事業處",
                "name_en": "Taipei Water Department",
                "hotline": "(02)8733-5678",
                "note_zh": "24 小時客服專線；代表號 (02)2366-8388。供水範圍為臺北市及新北市永和、新店全部與汐止、中和、三重部分地區。",
                "note_en": "24-hour hotline; main line (02)2366-8388. Serves Taipei City and parts of New Taipei (Yonghe, Xindian, and parts of Xizhi, Zhonghe, Sanchong).",
                "url": "https://www.water.gov.taipei/"
            },
            {
                "provider": "taipower",
                "name_zh": "台灣電力公司",
                "name_en": "Taiwan Power Company (Taipower)",
                "hotline": "1911",
                "note_zh": "24 小時客服專線，免付費（公共電話除外），通話時間限制 5 分鐘；總機 02-23651234。",
                "note_en": "24-hour toll-free hotline (except payphones), 5-minute call limit; main line 02-23651234.",
                "url": "https://service.taipower.com.tw/nds/"
            }
        ]
    }))
    .into_response()
}

async fn export_csv(
    State(app): State<App>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let (outages, _, _) = refresh(&app).await;
    let now = now_epoch();
    let mut f = parse_filter(&q);
    if !q.contains_key("limit") {
        f.limit = 5000;
    }
    let mut csv = String::from(
        "id,kind,subtype,provider,unit,county,district,status,start,end,category,reason,area,households,contact,url\n",
    );
    for o in outages.iter().filter(|o| matches(o, &f, now)).take(f.limit) {
        let fields = [
            o.id.clone(),
            o.kind.clone(),
            o.subtype.clone(),
            o.provider.clone(),
            o.unit.clone(),
            o.county.clone(),
            o.district.clone(),
            o.status(now).to_string(),
            o.start.clone(),
            o.end.clone(),
            o.category.clone(),
            o.reason.clone(),
            o.area.clone(),
            o.households.map(|n| n.to_string()).unwrap_or_default(),
            o.contact.clone(),
            o.url.clone(),
        ];
        csv.push_str(
            &fields
                .iter()
                .map(|s| csv_escape(s))
                .collect::<Vec<_>>()
                .join(","),
        );
        csv.push('\n');
    }
    (
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"taiwan-utility-outage.csv\"",
            ),
        ],
        csv,
    )
        .into_response()
}

// ---------- systemd socket activation + idle auto-exit (house pattern) ----------



// ---- Batch B flagship rollout: local AI gate + evidence + PMTiles info ----
fn ai_gate_b() -> &'static std::sync::atomic::AtomicBool {
    static GATE: std::sync::OnceLock<std::sync::atomic::AtomicBool> = std::sync::OnceLock::new();
    GATE.get_or_init(|| std::sync::atomic::AtomicBool::new(
        std::env::var("AI_ENABLED").map(|v| v.trim() != "0").unwrap_or(true)))
}
fn ai_enabled_b() -> bool { ai_gate_b().load(std::sync::atomic::Ordering::Relaxed) }
async fn ai_status_h() -> axum::Json<serde_json::Value> {
    axum::Json(ai_feature::status(ai_enabled_b(), "127.0.0.1:11434"))
}
async fn ai_start_h() -> axum::Json<serde_json::Value> {
    ai_gate_b().store(true, std::sync::atomic::Ordering::Relaxed);
    axum::Json(ai_feature::status(ai_enabled_b(), "127.0.0.1:11434"))
}
async fn ai_stop_h() -> axum::Json<serde_json::Value> {
    ai_gate_b().store(false, std::sync::atomic::Ordering::Relaxed);
    axum::Json(ai_feature::status(false, "127.0.0.1:11434"))
}
async fn ai_task_h(axum::Json(req): axum::Json<serde_json::Value>) -> axum::Json<serde_json::Value> {
    let enabled = ai_enabled_b();
    axum::Json(tokio::task::spawn_blocking(move || {
        ai_feature::run_task(enabled, &req, "water and power outage lookup; absence of a text match is not proof of no outage", "127.0.0.1:11434")
    }).await.unwrap_or_else(|_| serde_json::json!({"status":"cannot_judge","cannot_judge":true,"reason":"task_panicked"})))
}
async fn evidence_h() -> axum::Json<serde_json::Value> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs()).unwrap_or(0);
    axum::Json(serde_json::json!({
        "service": "taiwan-utility-outage",
        "evidence_status": "partial",
        "provenance_zh": "資料來源清單見 README.md 與 docs/API.md；本服務未儲存逐筆來源紀錄，未記錄者為 cannot_judge，不代表安全/正常/合格",
        "provenance_en": "Sources are listed in README.md and docs/API.md; per-record provenance is not stored by this service and unrecorded provenance is cannot_judge, never safe",
        "per_record_provenance": "cannot_judge",
        "ai_status_endpoint": "/api/ai/status",
        "generated_at_unix": now
    }))
}

async fn pmtiles_info_h() -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({
        "service": "taiwan-utility-outage", "status": "cannot_judge", "judgeable": false,
        "format": "PMTiles v3 (MVT, uncompressed)",
        "reason_zh": "PMTiles v3 writer 已納入 src/pmtiles.rs（含單元測試），但本批尚未將本服務 collection 接上封存產生；回 cannot_judge，絕不回空檔或臆測幾何",
        "reason_en": "PMTiles v3 writer is included (src/pmtiles.rs, unit-tested) but no collection of this service is wired to archive generation in this batch; cannot_judge, never an empty or guessed archive",
        "existing_geo_endpoints": ["/api/outages.geojson"],
        "max_zoom_range": [0, 14],
        "languages": ["zh-TW", "en", "ja", "ko", "fr", "de"],
        "i18n_note": "Homepage main copy only in six languages; untranslated content remains zh-TW/en (partial, labelled in UI)"
    }))
}

#[tokio::main]
async fn main() {
    let app_state = App {
        cache: Arc::new(Mutex::new(None)),
    };
    let app = Router::new()
        .route("/", get(|| async { Html(INDEX) }))
        .route("/api/ai/status", axum::routing::get(ai_status_h))
        .route("/api/ai/start", axum::routing::post(ai_start_h))
        .route("/api/ai/stop", axum::routing::post(ai_stop_h))
        .route("/api/ai/task", axum::routing::post(ai_task_h))
        .route("/api/evidence", axum::routing::get(evidence_h))
        .route("/api/pmtiles", axum::routing::get(pmtiles_info_h))
        .route("/api/health", get(health))
        .route("/api/sources", get(sources_api))
        .route("/api/dashboard", get(dashboard))
        .route("/api/outages", get(outages_api))
        .route("/api/outages.geojson", get(outages_geojson))
        .route("/api/outages/{id}", get(outage_detail))
        .route("/api/address-check", get(address_check))
        .route("/api/contacts", get(contacts_api))
        .route("/api/export/outages.csv", get(export_csv))
        .with_state(app_state)
        ;
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8920);
    let addr = service_core::resolve_bind(std::env::var("BIND_ADDR").ok().as_deref(), None, port);
    println!("taiwan-utility-outage listening on http://{addr}");
    let listener = match service_core::runtime::make_listener(&addr).await {
        Ok(v) => v,
        Err(e) => { eprintln!("error: cannot bind {addr}: {e} (address already in use or invalid; set PORT or BIND_ADDR to a free address)"); std::process::exit(1); }
    };
    let activity = std::sync::Arc::new(service_core::Activity::new());
    let idle_secs = service_core::idle_secs_from_env();
    let app = service_core::runtime::with_activity_tracking(app, activity.clone());
    if let Err(e) = axum::serve(listener, app)
        .with_graceful_shutdown(service_core::runtime::shutdown_signal(activity, idle_secs))
        .await { eprintln!("error: server failed: {e }"); std::process::exit(1); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_taiwater_low_pressure_and_outage() {
        let body = r#"[
          {"案件編號":"202612240101","區處":"第四區管理處","場所":"台中給水廠","連絡電話":"04-22442469","案件日期時間":"2026-12-25 08:30:00","恢復日期時間":"2026-12-25 18:30:00","案件類型":"計畫性","影響戶數":"992","影響縣市":"臺中市","影響行政區":"北區","停水地區":"null","停水原因":"[]","降壓地區":"臺中市/北區/北興街。","降壓原因":"[汰換管線工程]"},
          {"案件編號":"202612250018","區處":"第五區管理處","場所":"竹崎營運所","連絡電話":"05-2611075","案件日期時間":"2026-12-25 11:51:00","恢復日期時間":"2026-12-25 20:00:00","案件類型":"非計畫性","影響戶數":"72","影響縣市":"嘉義縣","影響行政區":"竹崎鄉","停水地區":"嘉義縣/竹崎鄉/塘興村。","停水原因":"[管線漏水搶修]","降壓地區":"null","降壓原因":"[]"}
        ]"#;
        let rows = parse_taiwater(body).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].subtype, "low_pressure");
        assert_eq!(rows[0].reason, "汰換管線工程");
        assert_eq!(rows[0].households, Some(992));
        assert!(rows[0].url.ends_with("/view/202612240101"));
        assert_eq!(rows[1].subtype, "outage");
        assert_eq!(rows[1].start, "2026-12-25 11:51");
        assert!(rows[1].lat.is_some());
    }

    #[test]
    fn parse_taipei_water_roc_daily_window() {
        let body = r#"[{"SW_No":"11538041A19S0017","Date":"115年12月28日~116年01月03日","Time":"10:00~16:00","SW_Area":"臺北市中山區長春路(林森北路至新生北路2段)","Title":"x","Description":"x","MapUrl":"https://webs.water.gov.taipei/wateroff/xowb?SWNO=11538041A19S0017","PubDate":"115-12-24"}]"#;
        let rows = parse_taipei_water(body).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].county, "臺北市");
        assert_eq!(rows[0].district, "中山區");
        assert_eq!(rows[0].start, "2026-12-28 10:00");
        assert_eq!(rows[0].end, "2027-01-03 16:00");
        assert!(rows[0].daily_window);
        assert_eq!(rows[0].reason, ""); // no reason field upstream
        // Inside a daily window -> ongoing; overnight -> upcoming (not ended).
        let inside = parse_taipei("2026-12-30 12:00").unwrap();
        let overnight = parse_taipei("2026-12-30 20:00").unwrap();
        assert_eq!(rows[0].status(inside), "ongoing");
        assert_eq!(rows[0].status(overnight), "upcoming");
    }

    #[test]
    fn parse_taipower_branch_html() {
        let html = r#"<a name="20261224"></a><div class="ListTable"><table>
          <caption>工作停電日期 ( 非限電 )：115 年 12 月 24 日</caption>
          <tbody><tr><th class="time">停電時段</th><th class="note">停電地區</th></tr>
          <tr><td class="time">自 0 時 0 分至 3 時 0 分</td>
          <td class="note">H25011(新增設線路施工)<br>桃園市八德區友聯街５２號，桃園市八德區豐田路１０１號等</td></tr>
          <tr><td class="time">自 23 時 0 分至 0 時 39 分</td>
          <td class="note">H74750(饋線事故復原)<br>台北市中山區一江街８號等</td></tr>
          </tbody></table></div>"#;
        let branch = &BRANCHES[5]; // d103 桃園
        let rows = parse_taipower_branch(html, branch, "https://example.invalid/x");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].county, "桃園市");
        assert_eq!(rows[0].district, "八德區");
        assert_eq!(rows[0].reason, "新增設線路施工");
        assert!(rows[0].area.contains("友聯街52號")); // fullwidth normalized
        assert_eq!(rows[0].start, "2026-12-24 00:00");
        assert_eq!(rows[0].end, "2026-12-24 03:00");
        // Cross-midnight end rolls to next day; 台 normalized to 臺.
        assert_eq!(rows[1].county, "臺北市");
        assert_eq!(rows[1].end, "2026-12-25 00:39");
        assert_eq!(rows[1].contact, "1911");
    }

    #[test]
    fn branch_index_discovery() {
        let html = r#"<a href="https://service.taipower.com.tw/branch/d103/xcnotice?xsmsid=0M242581312675626779?&amp;SiteID=1">桃園區處</a>"#;
        let map = parse_branch_index(html);
        assert_eq!(map.get("d103").map(|s| s.as_str()), Some("0M242581312675626779"));
        assert_eq!(BRANCHES.len(), 24);
    }

    #[test]
    fn county_district_extraction() {
        assert_eq!(
            extract_county_district("新北市新店區安德街153~173號"),
            ("新北市".into(), "新店區".into())
        );
        assert_eq!(
            extract_county_district("嘉義縣竹崎鄉塘興村"),
            ("嘉義縣".into(), "竹崎鄉".into())
        );
        assert_eq!(extract_county_district("某路123號"), ("".into(), "".into()));
    }

    #[test]
    fn geo_jitter_deterministic_and_county_level() {
        let a = geo_for("桃園市", "seed-1");
        let b = geo_for("桃園市", "seed-1");
        assert_eq!(a, b);
        assert_eq!(a.2, "county_center_approx");
        assert_eq!(geo_for("不存在縣", "x").2, "none");
    }

    #[test]
    fn csv_escape_formula_guard() {
        assert_eq!(csv_escape("=SUM(A1)"), "\"'=SUM(A1)\"");
        assert_eq!(csv_escape("a\"b"), "\"a\"\"b\"");
    }

    #[test]
    fn time_roundtrip() {
        let e = parse_taipei("2026-12-25 18:12").unwrap();
        assert_eq!(fmt_taipei(e), "2026-12-25 18:12");
    }
}
