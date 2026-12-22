//! Values pushed through the local API. Each namespace (one per token or
//! add-on) is one data topic, `ext.<ns>`, whose value is an object of keys.

use serde_json::{Map, Value};

pub const TOPIC_PREFIX: &str = "ext.";
pub const MAX_KEYS: usize = 64;
/// Serialized size of one namespace.
pub const MAX_NS_BYTES: usize = 32 * 1024;
pub const MAX_VALUE_BYTES: usize = 4 * 1024;

pub fn topic(ns: &str) -> String {
    format!("{TOPIC_PREFIX}{ns}")
}

/// The namespace of an `ext.<ns>` topic, if valid.
pub fn ns_of(topic: &str) -> Option<&str> {
    topic
        .strip_prefix(TOPIC_PREFIX)
        .filter(|ns| super::valid_id(ns))
}

/// Value keys: like ids, plus dots for grouping ("gpu.temp").
pub fn valid_key(k: &str) -> bool {
    !k.is_empty()
        && k.len() <= 64
        && k.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.'))
}

/// Merges an update into a namespace. `null` removes a key. On any error
/// nothing changes.
pub fn merge(
    current: &Map<String, Value>,
    update: &Map<String, Value>,
) -> Result<Map<String, Value>, String> {
    let mut next = current.clone();
    for (k, v) in update {
        if !valid_key(k) {
            return Err(format!("bad key {k:?}: use a-z, 0-9, - _ . (max 64)"));
        }
        if v.is_null() {
            next.remove(k);
            continue;
        }
        if serde_json::to_string(v)
            .map(|s| s.len())
            .unwrap_or(usize::MAX)
            > MAX_VALUE_BYTES
        {
            return Err(format!("value {k} is larger than 4 KB"));
        }
        next.insert(k.clone(), v.clone());
    }
    if next.len() > MAX_KEYS {
        return Err(format!("at most {MAX_KEYS} keys per token"));
    }
    if serde_json::to_string(&next)
        .map(|s| s.len())
        .unwrap_or(usize::MAX)
        > MAX_NS_BYTES
    {
        return Err("values are larger than 32 KB in total".into());
    }
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn obj(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn merge_and_remove() {
        let a = merge(
            &Map::new(),
            &obj(json!({"temp": 21.5, "door.front": "open"})),
        )
        .unwrap();
        let b = merge(&a, &obj(json!({"temp": null}))).unwrap();
        assert_eq!(Value::Object(b), json!({"door.front": "open"}));
    }

    #[test]
    fn limits() {
        assert!(merge(&Map::new(), &obj(json!({"Bad Key": 1}))).is_err());
        assert!(merge(&Map::new(), &obj(json!({"x": "a".repeat(5000)}))).is_err());
        let many: Map<String, Value> = (0..65).map(|i| (format!("k{i}"), json!(i))).collect();
        assert!(merge(&Map::new(), &many).is_err());
    }

    #[test]
    fn topics() {
        assert_eq!(ns_of(&topic("weather")), Some("weather"));
        assert_eq!(ns_of("ext.../x"), None);
        assert_eq!(ns_of("cpu"), None);
    }
}
