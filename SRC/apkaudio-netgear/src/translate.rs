// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! The M4350's words into APK.audio's words — the one table that does it.
//!
//! WHY THIS EXISTS (2026-10-30 audit, NETGEAR #2). `device`, `poe` and
//! `neighbors` used to be the switch's own bodies under names that did not say
//! so, so every consumer was bound to whatever NETGEAR's firmware calls a field
//! this year. Now the vendor body goes out ONLY under a `-vendor` leaf (read at
//! your own risk, byte for byte what `netgear-cli` prints) and the plain name
//! carries a document whose keys this repository chose and pins below with a
//! golden test per collection (`tests/fixtures/m4350/*.json` → `*.apk.json`).
//!
//! THE RULES. A field the switch did not send is `null`, never a default — absent
//! is not false (the PRINTERS rule). Units are SI and named in the key
//! (`power_w`, `limit_w`). Enumerations become lower-case words; a number this
//! table does not know becomes `"unknown"` plus the raw value under `*_code`,
//! so a firmware that grows a state is visible rather than mislabelled. MACs
//! are spelled by `apkaudio_maclookup::Mac` (upper-case, colon groups).
//!
//! Each document carries `schema` (`netgear.<leaf>/<n>`): bump `<n>` when a key
//! is renamed or its meaning changes.
//!
//! NOTHING HERE TALKS TO A SWITCH OR A BROKER: `Value` in, `Value` out.

use apkaudio_maclookup::Mac;
use serde_json::{json, Map, Value};

/// One translated leaf: its APK name, the `-vendor` leaf its body also goes out
/// under, and the function between them. The agent's reads table and
/// `publish::LEAVES` are both built from this, so the three cannot disagree.
pub struct Translation {
    pub leaf: &'static str,
    pub vendor_leaf: &'static str,
    pub translate: fn(&Value) -> Value,
}

/// THE table. Order is publication order.
pub const TRANSLATIONS: [Translation; 3] = [
    Translation { leaf: "device", vendor_leaf: "device-vendor", translate: device },
    Translation { leaf: "poe", vendor_leaf: "poe-vendor", translate: poe },
    Translation { leaf: "neighbors", vendor_leaf: "neighbors-vendor", translate: neighbors },
];

/// The translation whose vendor leaf is `vendor_leaf`, if any.
pub fn for_vendor_leaf(vendor_leaf: &str) -> Option<&'static Translation> {
    TRANSLATIONS.iter().find(|t| t.vendor_leaf == vendor_leaf)
}

/// Who a switch is, from its `device_info` answer — never from its address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwitchIdentity {
    pub serial: Option<String>,
    pub mac: Option<String>,
}

impl SwitchIdentity {
    /// Did the switch name itself at all (a real serial or a MAC)?
    pub fn is_known(&self) -> bool {
        self.serial.is_some() || self.mac.is_some()
    }

    /// The contract's D2 device id (`apkaudio_contracts::device_publish::
    /// Sighting::device_id`): `netgear:<serial>`, else `netgear:<base MAC>`,
    /// else — only for a switch that has not answered `device_info` yet —
    /// `netgear:<host>`. The topic key is this value through the sanitiser.
    pub fn device_id(&self, host: &str) -> String {
        device_id(self.serial.as_deref(), self.mac.as_deref().unwrap_or(host))
    }
}

/// The D2 id for a switch that has not named itself: its address, said as a
/// location. Used only before the first `device_info` answer.
pub fn located_id(host: &str) -> String {
    device_id(None, host)
}

fn device_id(serial: Option<&str>, address: &str) -> String {
    apkaudio_contracts::device_publish::Sighting::new(crate::publish::PROTO, address)
        .serial(serial.unwrap_or(""))
        .device_id()
}

/// The identity a `device_info` body states, if it states one.
pub fn identity_of(device_info: &Value) -> SwitchIdentity {
    let info = &device_info["deviceInfo"];
    let serial = str_at(&info["details"][0], "sn")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !apkaudio_contracts::identity::is_placeholder_serial(s));
    let mac = str_at(info, "mac").and_then(mac_word).filter(|m| m != "00:00:00:00:00:00");
    SwitchIdentity { serial, mac }
}

/// `device_info` → `netgear.device/1`.
pub fn device(body: &Value) -> Value {
    let info = &body["deviceInfo"];
    let details = &info["details"][0];
    let identity = identity_of(body);
    let temperatures: Vec<Value> = rows(&info["sensor"][0]["details"])
        .map(|s| json!({ "sensor": s.get("desc").cloned().unwrap_or(Value::Null), "c": num(s.get("temp")) }))
        .collect();
    let fans: Vec<Value> = rows(&info["fan"][0]["details"])
        .map(|f| {
            json!({
                "fan": f.get("desc").cloned().unwrap_or(Value::Null),
                "rpm": num(f.get("speed")),
                "duty_percent": num(f.get("dutyLevel")),
            })
        })
        .collect();
    json!({
        "schema": "netgear.device/1",
        "name": opt_str(str_at(info, "name")),
        "model": opt_str(str_at(details, "model")),
        "serial": identity.serial,
        "mac": identity.mac,
        "firmware": opt_str(str_at(details, "fwVer")),
        "uptime": opt_str(str_at(details, "upTime")),
        "poe_capable": info.get("poe").and_then(flag),
        "cpu_percent": percent(&info["cpu"][0]["usage"]),
        "memory_percent": percent(&info["memory"][0]["usage"]),
        "temperatures": temperatures,
        "fans": fans,
    })
}

/// `swcfg_poe` → `netgear.poe/1`.
pub fn poe(body: &Value) -> Value {
    let ports: Vec<Value> = rows(&body["poePortConfig"])
        .map(|p| {
            let (state, state_code) = word(p.get("status"), &[(0, "disabled"), (1, "searching"), (2, "delivering"), (3, "fault"), (4, "test"), (5, "other-fault")]);
            let (priority, priority_code) = word(p.get("priority"), &[(0, "low"), (1, "medium"), (2, "high"), (3, "critical")]);
            let (mode, mode_code) = word(p.get("powerMode"), &[(1, "802.3af"), (2, "802.3at"), (3, "802.3bt-3"), (4, "802.3bt-4"), (7, "auto")]);
            json!({
                "port": port_name(p),
                "enabled": p.get("enable").and_then(flag),
                "state": state, "state_code": state_code,
                // currentPower is hundredths of a watt, powerLimit milliwatts —
                // what NETWORK.Switch's poe.js divides by, measured on an M4350.
                "power_w": scaled(p.get("currentPower"), 100.0),
                "class": num(p.get("classification")),
                "limit_w": scaled(p.get("powerLimit"), 1000.0),
                "priority": priority, "priority_code": priority_code,
                "mode": mode, "mode_code": mode_code,
                "schedule": p.get("schedule").and_then(Value::as_str).filter(|s| !s.is_empty()),
            })
        })
        .collect();
    json!({ "schema": "netgear.poe/1", "ports": ports })
}

/// `neighbor` → `netgear.neighbors/1`.
pub fn neighbors(body: &Value) -> Value {
    let rows: Vec<Value> = rows(&body["lldpRemoteDevice"]["rows"])
        .map(|n| {
            json!({
                "port": port_name(n),
                "mac": n.get("hostMacAddress").and_then(Value::as_str).and_then(mac_word),
                "ip": n.get("hostIpAddress").and_then(Value::as_str).filter(|s| !s.is_empty()),
                "hostname": n.get("hostName").and_then(Value::as_str).filter(|s| !s.is_empty()),
                "source": n.get("source").and_then(Value::as_str).filter(|s| !s.is_empty()),
                "remote_port": n.get("remotePortId").and_then(Value::as_str).filter(|s| !s.is_empty()),
                "description": n.get("systemDescription").and_then(Value::as_str).filter(|s| !s.is_empty()),
            })
        })
        .collect();
    json!({ "schema": "netgear.neighbors/1", "neighbors": rows })
}

// ---------------------------------------------------------------- helpers

fn rows(v: &Value) -> impl Iterator<Item = &Map<String, Value>> {
    v.as_array().into_iter().flatten().filter_map(Value::as_object)
}

fn str_at<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

fn opt_str(s: Option<&str>) -> Value {
    s.map(|s| Value::String(s.to_string())).unwrap_or(Value::Null)
}

fn mac_word(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    Some(Mac::parse_any(t).map(|m| m.to_string()).unwrap_or_else(|| t.to_string()))
}

/// The port's own label: `portName`/`port` as a string, else `portNum`.
fn port_name(p: &Map<String, Value>) -> Value {
    for key in ["portName", "port", "portNum"] {
        match p.get(key) {
            Some(Value::String(s)) if s.contains('/') => return Value::String(s.clone()),
            _ => {}
        }
    }
    for key in ["port", "portNum"] {
        match p.get(key) {
            Some(Value::String(s)) if !s.is_empty() => return Value::String(s.clone()),
            Some(Value::Number(n)) => return Value::String(n.to_string()),
            _ => {}
        }
    }
    Value::Null
}

fn flag(v: &Value) -> Option<bool> {
    match v {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => n.as_i64().map(|i| i != 0),
        _ => None,
    }
}

fn num(v: Option<&Value>) -> Value {
    match v {
        Some(Value::Number(n)) => Value::Number(n.clone()),
        _ => Value::Null,
    }
}

fn scaled(v: Option<&Value>, by: f64) -> Value {
    v.and_then(Value::as_f64).map(|x| json!((x / by * 1000.0).round() / 1000.0)).unwrap_or(Value::Null)
}

fn percent(v: &Value) -> Value {
    match v {
        Value::Number(n) => Value::Number(n.clone()),
        Value::String(s) => s.trim().trim_end_matches('%').trim().parse::<f64>().map(|x| json!(x)).unwrap_or(Value::Null),
        _ => Value::Null,
    }
}

/// An enumeration code to its word: `(word, code)`; an unknown code is
/// `("unknown", code)` and an absent one `(null, null)`.
fn word(v: Option<&Value>, table: &[(i64, &str)]) -> (Value, Value) {
    match v.and_then(Value::as_i64) {
        None => (Value::Null, Value::Null),
        Some(code) => {
            let w = table.iter().find(|(c, _)| *c == code).map(|(_, w)| *w).unwrap_or("unknown");
            (Value::String(w.to_string()), json!(code))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/m4350").join(name);
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    /// One golden per collection: the M4350 envelope the stub serves in,
    /// the APK document out. A change to either side shows up as a diff here.
    #[test]
    fn every_collection_matches_its_golden() {
        for (t, vendor, golden) in [
            (&TRANSLATIONS[0], "device_info.json", "device.apk.json"),
            (&TRANSLATIONS[1], "swcfg_poe.json", "poe.apk.json"),
            (&TRANSLATIONS[2], "neighbor.json", "neighbors.apk.json"),
        ] {
            let got = (t.translate)(&fixture(vendor));
            assert_eq!(got, fixture(golden), "{} drifted from tests/fixtures/m4350/{golden}:\n{}", t.leaf, serde_json::to_string_pretty(&got).unwrap());
        }
    }

    #[test]
    fn no_vendor_key_survives_translation() {
        for (t, vendor) in [(&TRANSLATIONS[0], "device_info.json"), (&TRANSLATIONS[1], "swcfg_poe.json"), (&TRANSLATIONS[2], "neighbor.json")] {
            let text = (t.translate)(&fixture(vendor)).to_string();
            for vendor_key in ["deviceInfo", "fwVer", "\"sn\"", "poePortConfig", "currentPower", "lldpRemoteDevice", "hostMacAddress", "\"resp\""] {
                assert!(!text.contains(vendor_key), "{} still carries {vendor_key}: {text}", t.leaf);
            }
        }
    }

    #[test]
    fn identity_is_the_serial_then_the_mac() {
        let body = fixture("device_info.json");
        assert_eq!(identity_of(&body).device_id("10.0.0.1"), "netgear:STUB0000001");
        assert_eq!(identity_of(&body).device_id("10.0.0.99"), "netgear:STUB0000001", "a new address is the same switch");
        let no_serial = json!({"deviceInfo": {"mac": "28-94-01-7c-04-94", "details": [{"sn": "0000"}]}});
        assert_eq!(identity_of(&no_serial).device_id("10.0.0.1"), "netgear:28:94:01:7C:04:94");
        assert!(!identity_of(&json!({"resp": {}})).is_known(), "no identity is not an identity");
        assert_eq!(located_id("10.0.0.1"), "netgear:10.0.0.1");
    }

    #[test]
    fn absent_is_null_and_unknown_codes_are_kept() {
        let got = poe(&json!({"poePortConfig": [{"port": "1/0/9", "status": 42}]}));
        let p = &got["ports"][0];
        assert_eq!(p["state"], "unknown");
        assert_eq!(p["state_code"], 42);
        assert!(p["enabled"].is_null() && p["power_w"].is_null() && p["priority"].is_null());
        assert_eq!(device(&json!({}))["poe_capable"], Value::Null);
    }
}
