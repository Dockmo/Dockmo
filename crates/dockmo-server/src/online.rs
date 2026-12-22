//! The optional internet widgets (weather, headlines, exchange rates).
//!
//! Off by default. When a switch is on in the PC settings, this PC (never the
//! phone) asks the named service directly, only while a phone shows that
//! widget, and caches the answer. Nothing is sent but the request itself;
//! weather also sends the coordinates the owner typed. See docs/PRIVACY.md.

use dockmo_core::config::OnlineConfig;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};

pub const WEATHER_HOST: &str = "api.open-meteo.com";
pub const AIR_HOST: &str = "air-quality-api.open-meteo.com";
pub const NEWS_HOST: &str = "hn.algolia.com";
pub const RATES_HOST: &str = "api.frankfurter.dev";

const MAX_BODY: u64 = 1_000_000;
/// After a failed request, wait this long before asking again.
const RETRY_AFTER: Duration = Duration::from_secs(300);

struct Entry {
    at: Instant,
    ok: bool,
    value: Value,
}

#[derive(Default)]
pub struct Online {
    cache: Mutex<HashMap<&'static str, Entry>>,
}

/// Sets the TLS provider for outgoing requests, once.
// ring is deprecated only for lacking post-quantum key exchange (same as cert.rs).
#[allow(deprecated)]
pub(crate) fn init_tls() {
    static PROVIDER: Once = Once::new();
    PROVIDER.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

fn get(url: &str) -> Result<String, String> {
    init_tls();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(6)))
        .https_only(true)
        .build()
        .into();
    let mut resp = agent.get(url).call().map_err(|e| e.to_string())?;
    resp.body_mut()
        .with_config()
        .limit(MAX_BODY)
        .read_to_string()
        .map_err(|e| e.to_string())
}

fn weather(c: &OnlineConfig) -> Result<Value, String> {
    if !(-90.0..=90.0).contains(&c.weather_lat) || !(-180.0..=180.0).contains(&c.weather_lon) {
        return Err("bad coordinates".into());
    }
    let unit = if c.weather_fahrenheit {
        "fahrenheit"
    } else {
        "celsius"
    };
    let url = format!(
        "https://{WEATHER_HOST}/v1/forecast?latitude={:.3}&longitude={:.3}\
         &current=temperature_2m,apparent_temperature,weather_code,wind_speed_10m,relative_humidity_2m,is_day\
         &daily=weather_code,temperature_2m_max,temperature_2m_min&forecast_days=5&timezone=auto&temperature_unit={unit}",
        c.weather_lat, c.weather_lon
    );
    parse_weather(&get(&url)?, c.weather_fahrenheit)
}

pub fn parse_weather(body: &str, fahrenheit: bool) -> Result<Value, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let cur = &v["current"];
    let temp = cur["temperature_2m"].as_f64().ok_or("no temperature")?;
    let daily = &v["daily"];
    let days: Vec<Value> = (0..5)
        .filter_map(|i| {
            Some(json!({
                "date": daily["time"][i].as_str()?,
                "code": daily["weather_code"][i].as_i64()?,
                "max": daily["temperature_2m_max"][i].as_f64()?,
                "min": daily["temperature_2m_min"][i].as_f64()?,
            }))
        })
        .collect();
    Ok(json!({
        "temp": temp,
        "feels": cur["apparent_temperature"].as_f64(),
        "code": cur["weather_code"].as_i64().unwrap_or(-1),
        "wind": cur["wind_speed_10m"].as_f64(),
        "humidity": cur["relative_humidity_2m"].as_f64(),
        "day": cur["is_day"].as_i64().unwrap_or(1) == 1,
        "unit": if fahrenheit { "F" } else { "C" },
        "days": days,
    }))
}

fn air(c: &OnlineConfig) -> Result<Value, String> {
    if !(-90.0..=90.0).contains(&c.weather_lat) || !(-180.0..=180.0).contains(&c.weather_lon) {
        return Err("bad coordinates".into());
    }
    let url = format!(
        "https://{AIR_HOST}/v1/air-quality?latitude={:.3}&longitude={:.3}&current=us_aqi,european_aqi,pm2_5,pm10,ozone,nitrogen_dioxide",
        c.weather_lat, c.weather_lon
    );
    parse_air(&get(&url)?)
}

pub fn parse_air(body: &str) -> Result<Value, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let cur = &v["current"];
    let us = cur["us_aqi"].as_f64().ok_or("no index")?;
    Ok(json!({
        "us_aqi": us,
        "eu_aqi": cur["european_aqi"].as_f64(),
        "pm2_5": cur["pm2_5"].as_f64(),
        "pm10": cur["pm10"].as_f64(),
        "ozone": cur["ozone"].as_f64(),
        "no2": cur["nitrogen_dioxide"].as_f64(),
    }))
}

fn news() -> Result<Value, String> {
    let url = format!("https://{NEWS_HOST}/api/v1/search?tags=front_page&hitsPerPage=12");
    parse_news(&get(&url)?)
}

pub fn parse_news(body: &str) -> Result<Value, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let items: Vec<Value> = v["hits"]
        .as_array()
        .ok_or("no hits")?
        .iter()
        .filter_map(|h| {
            Some(json!({
                "title": h["title"].as_str()?.chars().take(200).collect::<String>(),
                "points": h["points"].as_i64().unwrap_or(0),
                "comments": h["num_comments"].as_i64().unwrap_or(0),
            }))
        })
        .collect();
    Ok(json!({ "items": items }))
}

fn clean_code(s: &str) -> Option<String> {
    let u = s.trim().to_ascii_uppercase();
    (u.len() == 3 && u.chars().all(|c| c.is_ascii_alphabetic())).then_some(u)
}

fn rates(c: &OnlineConfig) -> Result<Value, String> {
    let base = clean_code(&c.rates_base).ok_or("bad base currency")?;
    let symbols: Vec<String> = c
        .rates_symbols
        .iter()
        .filter_map(|s| clean_code(s))
        .take(12)
        .collect();
    if symbols.is_empty() {
        return Err("no currencies".into());
    }
    let url = format!(
        "https://{RATES_HOST}/v1/latest?base={base}&symbols={}",
        symbols.join(",")
    );
    parse_rates(&get(&url)?, &symbols)
}

pub fn parse_rates(body: &str, order: &[String]) -> Result<Value, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let rates = v["rates"].as_object().ok_or("no rates")?;
    let list: Vec<Value> = order
        .iter()
        .filter_map(|s| Some(json!({ "code": s, "rate": rates.get(s)?.as_f64()? })))
        .collect();
    Ok(
        json!({ "base": v["base"].as_str().unwrap_or(""), "date": v["date"].as_str().unwrap_or(""), "rates": list }),
    )
}

impl Online {
    /// The value for an online topic: `{"off":true}` when its switch is off,
    /// a cached answer while fresh, otherwise a new request.
    pub fn value(&self, topic: &'static str, c: &OnlineConfig) -> Value {
        let (on, ttl) = match topic {
            "ed_weather" => (c.weather, 900),
            "ed_air" => (c.air, 1800),
            "ed_news" => (c.news, 600),
            _ => (c.rates, 3600),
        };
        if !on {
            self.cache
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(topic);
            return json!({ "off": true });
        }
        {
            let g = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(e) = g.get(topic) {
                let age = e.at.elapsed();
                if (e.ok && age < Duration::from_secs(ttl)) || (!e.ok && age < RETRY_AFTER) {
                    return e.value.clone();
                }
            }
        }
        let result = match topic {
            "ed_weather" => weather(c),
            "ed_air" => air(c),
            "ed_news" => news(),
            _ => rates(c),
        };
        let mut g = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        match result {
            Ok(value) => {
                g.insert(
                    topic,
                    Entry {
                        at: Instant::now(),
                        ok: true,
                        value: value.clone(),
                    },
                );
                value
            }
            Err(err) => {
                tracing::debug!("{topic}: {err}");
                // Keep showing the last good answer, marked old.
                let mut value = match g.get(topic) {
                    Some(e) if e.value.get("error").is_none() => e.value.clone(),
                    _ => json!({}),
                };
                value["error"] = json!("unreachable");
                g.insert(
                    topic,
                    Entry {
                        at: Instant::now(),
                        ok: false,
                        value: value.clone(),
                    },
                );
                value
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weather_parse() {
        let body = r#"{"current":{"temperature_2m":12.5,"apparent_temperature":10.1,"weather_code":3,"wind_speed_10m":14.0,"relative_humidity_2m":70,"is_day":1},
          "daily":{"time":["2026-12-21","2026-12-22"],"weather_code":[3,61],"temperature_2m_max":[13.0,9.0],"temperature_2m_min":[5.0,4.0]}}"#;
        let v = parse_weather(body, false).unwrap();
        assert_eq!(v["temp"], 12.5);
        assert_eq!(v["unit"], "C");
        assert_eq!(v["days"].as_array().unwrap().len(), 2);
        assert!(parse_weather("{}", false).is_err());
    }

    #[test]
    fn air_parse() {
        let v = parse_air(r#"{"current":{"us_aqi":42,"european_aqi":30,"pm2_5":8.1,"pm10":12.0,"ozone":60.0,"nitrogen_dioxide":9.0}}"#).unwrap();
        assert_eq!(v["us_aqi"], 42.0);
        assert!(parse_air("{}").is_err());
    }

    #[test]
    fn news_and_rates_parse() {
        let n =
            parse_news(r#"{"hits":[{"title":"Hello","points":5,"num_comments":2},{"points":1}]}"#)
                .unwrap();
        assert_eq!(n["items"].as_array().unwrap().len(), 1);
        let r = parse_rates(
            r#"{"base":"USD","date":"2026-12-19","rates":{"EUR":0.9,"GBP":0.8}}"#,
            &["EUR".into(), "XXX".into(), "GBP".into()],
        )
        .unwrap();
        assert_eq!(r["rates"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn off_by_default_and_no_request() {
        let o = Online::default();
        let c = OnlineConfig::default();
        for t in ["ed_weather", "ed_air", "ed_news", "ed_rates"] {
            assert_eq!(o.value(t, &c), json!({ "off": true }));
        }
        assert_eq!(clean_code(" eur "), Some("EUR".into()));
        assert_eq!(clean_code("E/R"), None);
    }
}
