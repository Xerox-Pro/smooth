use serde_json::Value;
use smooth_core::date::Date;
use smooth_platform::{util, web};
pub const SITE: &str = "https://codex-reset.com/ja/";
pub struct Forecast {
    pub odds: String,
    pub signal: String,
    pub target: Option<i64>,
    pub post: String,
    pub url: String,
    pub updated: i64,
}
fn stamp(s: &str) -> Option<i64> {
    if !s.ends_with('Z') {
        return None;
    }
    let h: i64 = s.get(11..13)?.parse().ok()?;
    let m: i64 = s.get(14..16)?.parse().ok()?;
    let sec: i64 = s.get(17..19)?.parse().ok()?;
    Some(Date::parse(s)?.at(h * 60 + m) + sec)
}
// Some deadlines are published separately in the site's countdown module.
// Treat it as data only and match the exact post ID.
fn deadline(id: &str) -> Option<i64> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let home = web::get(SITE).ok()?;
    let hash = home.split("/assets/").find_map(|v| v.split_once("/app.js").map(|x| x.0))?;
    if hash.len() > 40 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let text = web::get(&format!("https://codex-reset.com/assets/{hash}/home-countdown.js")).ok()?;
    let data = text.split_once("OBSERVATION_DEADLINES = Object.freeze(")?.1.split_once(");")?.0;
    let map: Value = serde_json::from_str(data).ok()?;
    stamp(map[id].as_str()?)
}
fn parse(d: &Value) -> Option<Forecast> {
    let p = d.pointer("/reset_outlook/probabilities").filter(|v| v.is_object()).unwrap_or(&d["probabilities"]);
    let pct = |k: &str| p[k].as_u64().filter(|n| *n <= 100);
    let odds = format!("24h  {}%    48h  {}%", pct("rounded_24h")?, pct("rounded_48h")?);
    let s = &d["official_signal"];
    let announced = d["mode"] == "announced" && s.is_object();
    let level = if announced {
        "リセット予告あり"
    } else if s.is_object() {
        "示唆あり"
    } else {
        "予告なし"
    };
    let signal = match d.pointer("/signal_score/value").and_then(Value::as_u64).filter(|v| *v <= 100) {
        Some(n) => format!("{level}   ·   Tibo シグナル {n}/100"),
        None => level.to_string(),
    };
    let signal = if let Some(n) = d.pointer("/probabilities/signal_percent").and_then(Value::as_u64).filter(|n| *n <= 100 && s.is_object()) {
        format!("{level}  ·  Tibo 発言からの推定 {n}%")
    } else {
        signal
    };
    let target = if announced { s["window"]["target_at"].as_str().and_then(stamp).or_else(|| deadline(s["tweet_id"].as_str()?)) } else { None };
    let item = if s.is_object() { s } else { &d["latest_alert"] };
    let post = item["summary"].as_str().unwrap_or("").split("https://").next()?.split_whitespace().collect::<Vec<_>>().join(" ");
    let url = item["url"].as_str().filter(|v| v.starts_with("https://x.com/thsottiaux/status/")).unwrap_or(SITE).to_owned();
    Some(Forecast { odds, signal, target, post, url, updated: stamp(d["updated_at"].as_str()?)? })
}
pub fn fetch() -> Option<Forecast> {
    web::get("https://codex-reset.com/api/forecast?tz=Asia%2FTokyo&lang=ja").ok().and_then(|s| serde_json::from_str(&s).ok()).and_then(|d| parse(&d))
}
pub fn load(link: crate::jobs::Link) {
    util::thread("codex-forecast", move || {
        link.send(crate::jobs::Msg::Forecast(fetch()));
    });
}
pub fn jst(t: i64) -> String {
    let t = t + 32400;
    let d = Date::of(t);
    format!("{}/{} {:02}:{:02}", d.m, d.d, t / 3600 % 24, t / 60 % 60)
}
#[test]
fn scheduled() {
    let mut d = serde_json::json!({"updated_at":"2026-12-27T10:10:00Z","mode":"announced","probabilities":{"rounded_24h":18,"rounded_48h":33},"official_signal":{"window":{"target_at":"2026-12-28T00:00:00.000Z"}}});
    assert_eq!(jst(parse(&d).unwrap().target.unwrap()), "12/28 09:00");
    d["mode"] = "baseline".into();
    assert!(parse(&d).unwrap().target.is_none());
}
