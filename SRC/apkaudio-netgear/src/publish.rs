// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! Where a switch's answers go on the DataBus, and in what envelope.
//!
//! WHAT THIS OWNS. The topic each leaf is addressed by, the sanitisation that
//! makes a dotted IP a legal topic level, and the one envelope every payload
//! wears. It builds strings and `serde_json::Value`s and NOTHING else: no
//! broker client, no HTTP, no clock of its own. That is what makes the topic
//! grammar testable without a bus and without a switch, which is the whole
//! reason it is a module rather than four `format!`s inside the agent loop.
//!
//! THE FAMILY IS NOT NEW, AND THAT WAS THE FINDING. PLAN-365.01 said a topic
//! family had to be invented before anything could publish. It did not:
//! `APK.audio/System/Protocols/{proto}/{...path}` has been in the grammar all
//! along, and apk-plugin-runner's `module_topic()` (DISCOVERY.Engine/SRC/
//! RUNNER/src/lib.rs) DEFAULTS this crate to
//! `APK.audio/System/Protocols/netgear`. So the family is the one the runner
//! was already going to choose, `Device/` is the path head `apkaudio-visa` and `apkaudio-ptp`
//! already use for a thing on the far end of a wire, and the topic grammar
//! needs no change. `parses_as_the_protocols_family` below is that claim as a
//! test rather than as prose, and this crate's `cargo test` is what holds it now
//! (the root `check.sh contracts` lane that once ran the grammar is retired).
//!
//! WHY THE KEY IS SANITISED AND NOT VALIDATED. A serial is usually a legal
//! topic level, but a MAC (`28:94:…`) or the pre-identity host
//! (`10.201.100.164`) is not -- `is_segment` is `[A-Za-z0-9_-]+` -- so it is
//! coerced by the one house sanitiser rather than rejected.
//!
//! IDENTITY IS THE SERIAL, NEVER THE ADDRESS (2026-10-30 audit, NETGEAR #1).
//! The tree used to be keyed by the sanitised host, so a re-addressed switch
//! became a new device. It is now keyed by `device_info`'s serial (else its
//! base MAC); `host` rides in every envelope.
//!
//! WHY EVERY LEAF IS RETAINED. A port that is down stays down while this agent
//! is not running, and a display that opens an hour later must be told the last
//! thing the switch actually said rather than nothing at all. This is the same
//! rule `agent_state` states for a state word and the opposite of the one
//! `agent_counters` states for a sample: these are conclusions, not samples.

use apkaudio_contracts::topics::{is_segment, protocols, sanitize_segment, TopicError, ROOT};
use serde_json::{json, Value};

/// The protocol token this crate is addressed by. It is the token
/// `broker::protocol_token()` would return for a folder named `apkaudio-netgear`
/// and the lower-cased default `module_topic()` builds a topic from, so the two
/// agree by construction rather than by memory.
pub const PROTO: &str = "netgear";

/// The path head under the protocol: a thing on the far end of a wire, which is
/// how `apkaudio-visa` and `apkaudio-midi` already spell it.
pub const DEVICE_HEAD: &str = "Device";

/// Paged above the port count of every M4350 in the catalogue, so one page is
/// the whole switch. `main.rs` repeats them as the CLI's public contract.
pub const PORT_STATUS: &str = "/api/v1/swcfg_ports_status?indexPage=1&pageSize=200";
pub const NEIGHBORS: &str = "/api/v1/neighbor?indexPage=1&pageSize=9999";

/// One endpoint the agent reads per poll, and the leaf its VERBATIM body goes
/// out under. A leaf whose vendor body is also translated (see
/// `translate::TRANSLATIONS`) additionally publishes the APK document under the
/// translation's plain name.
pub struct Read {
    pub leaf: &'static str,
    pub path: &'static str,
}

/// EIGHT READS, ONE LOGIN, AND EVERY LEAF NAMED FOR ITS ENDPOINT — never for
/// the CLI subcommand (`netgear-cli ports` is `/api/v1/swcfg_port`, the
/// CONFIGURATION table; the status table is `ports-vendor`). `vlans` and `qos`
/// are compositions in the CLI and get no leaf (PLAN-792.01). `device_info` is
/// first because it names the switch (its serial is the topic key).
pub const READS: [Read; 8] = [
    Read { leaf: "device-vendor", path: "/api/v1/device_info" },
    Read { leaf: "ports-vendor", path: PORT_STATUS },
    Read { leaf: "ports-config", path: "/api/v1/swcfg_port" },
    Read { leaf: "poe-vendor", path: "/api/v1/swcfg_poe" },
    Read { leaf: "neighbors-vendor", path: NEIGHBORS },
    Read { leaf: "lag", path: "/api/v1/sw_lag_cfg" },
    Read { leaf: "networks", path: "/api/v1/profile/list" },
    Read { leaf: "profile-templates", path: "/api/v1/profile" },
];

/// Every leaf one switch publishes — what a consumer may expect.
///
/// A CLOSED set. `state` is first deliberately: it is the only leaf that can
/// be published when the switch is unreachable.
///
/// THE `-vendor` SUFFIX IS THE WHOLE OF A PROMISE (`SWITCH_PORTS_ROW.md`):
/// pass-through, NETGEAR's keys, read at your own risk. Since the 2026-10-30
/// audit the three leaves that used to be unmarked pass-throughs — `device`,
/// `poe`, `neighbors` — carry APK-owned documents (`translate.rs`) and their
/// raw bodies moved to `device-vendor`, `poe-vendor`, `neighbors-vendor`.
/// `ports-config`, `lag`, `networks` and `profile-templates` are still
/// verbatim and still unsuffixed: the NETWORK.Switch tabs that read them are
/// written against the vendor body, and translating them is the next step.
/// `leaves_are_the_reads_and_translations` holds this list to `READS` and
/// `TRANSLATIONS`.
pub const LEAVES: [&str; 12] = [
    "state",
    "device",
    "device-vendor",
    "ports-vendor",
    "ports-config",
    "poe",
    "poe-vendor",
    "neighbors",
    "neighbors-vendor",
    "lag",
    "networks",
    "profile-templates",
];

/// `APK.audio/System/Protocols/netgear/Device/{key}/{leaf}`.
///
/// `key` is WHO the switch is — its serial, else its base MAC
/// (`translate::identity_of`), never its address; the address travels as the
/// envelope's `host` field. The one exception is a switch that has never
/// answered `device_info`: the agent reports it unreachable under its host
/// (a location, not an identity) and forgets that topic the moment it learns
/// the serial. `key` is coerced by the house sanitiser, `leaf` is not: a leaf
/// is a literal from [`LEAVES`] and a leaf that needed coercing is a typo.
pub fn device_topic(key: &str, leaf: &str) -> Result<String, TopicError> {
    let segment = sanitize_segment(key);
    if !is_segment(&segment) {
        return Err(TopicError { what: "switch key", value: key.to_string() });
    }
    if !is_segment(leaf) {
        return Err(TopicError { what: "switch leaf", value: leaf.to_string() });
    }
    protocols(PROTO, &[DEVICE_HEAD, &segment, leaf])
}

/// Every switch, every leaf — what a display subscribes to.
pub fn device_wildcard() -> String {
    format!("{ROOT}/System/Protocols/{PROTO}/{DEVICE_HEAD}/+/+")
}

/// The one envelope. `data` is either the switch's own body, UNMODIFIED (a
/// `-vendor` leaf and the still-verbatim ones), or the APK document
/// `translate.rs` built from it. `host` is where the switch was reached;
/// `device` is the key the topic is filed under.
pub fn envelope(host: &str, device: &str, leaf: &str, at_ms: i64, data: Value) -> Value {
    json!({
        "host": host,
        "device": device,
        "leaf": leaf,
        "at": apkaudio_contracts::time::iso_from_unix_ms(at_ms),
        "atMs": at_ms,
        "source": "apkaudio-netgear",
        "data": data,
    })
}

/// What the agent says about one switch when it could not log in. Published to
/// the `state` leaf so a stale `ports-vendor` table is never the newest thing on
/// the bus about a switch that has gone away.
pub fn unreachable(host: &str, device: &str, at_ms: i64, why: &str) -> Value {
    json!({
        "host": host,
        "device": device,
        "leaf": "state",
        "at": apkaudio_contracts::time::iso_from_unix_ms(at_ms),
        "atMs": at_ms,
        "source": "apkaudio-netgear",
        "reachable": false,
        "error": why,
    })
}

/// What it says when the login succeeded and the reads below it are fresh.
pub fn reachable(host: &str, device: &str, at_ms: i64, leaves: &[&str]) -> Value {
    json!({
        "host": host,
        "device": device,
        "leaf": "state",
        "at": apkaudio_contracts::time::iso_from_unix_ms(at_ms),
        "atMs": at_ms,
        "source": "apkaudio-netgear",
        "reachable": true,
        "published": leaves,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use apkaudio_contracts::topics::{parse, ParsedTopic};

    /// The manifest netgear-agent compiles in parses, declares the loopback
    /// port and lists every key of config.ini's [netgear] that code reads
    /// (ROAD-3472).
    #[test]
    fn the_compiled_in_manifest_parses_and_reads_every_config_key() {
        let manifest = apkaudio_contracts::embedded_manifest!().expect("agent.toml parses");
        assert_eq!(manifest.name, "netgear");
        assert_eq!(manifest.telemetry_port, 8204);
        let config = apk_plugin_runner::ini_to_json(include_str!("../config.ini"));
        let keys: Vec<&str> = config["netgear"].as_object().unwrap().keys().map(String::as_str).collect();
        // `enabled` is read by apk-plugin-runner (module_enabled), `topic_publish`
        // by the shell's bus-ledger.js — both listed in agent.toml [config].
        assert_eq!(manifest.unread_config_keys(keys), Some(0), "every [netgear] key is read — `enabled` by the runner (module_enabled)");
    }

    /// The claim PLAN-365.01 turned on: no contracts change is needed, because
    /// the grammar already parses this. If this ever fails, a family really
    /// does have to be declared and step 1 of that plan is back.
    #[test]
    fn parses_as_the_protocols_family() {
        let topic = device_topic("STUB0000001", "ports-vendor").unwrap();
        assert_eq!(
            topic,
            "APK.audio/System/Protocols/netgear/Device/STUB0000001/ports-vendor"
        );
        match parse(&topic) {
            ParsedTopic::Protocols { proto, path } => {
                assert_eq!(proto, "netgear");
                assert_eq!(path, vec!["Device", "STUB0000001", "ports-vendor"]);
            }
            other => panic!("{topic} parsed as {other:?}, not the Protocols family"),
        }
    }

    /// LEAVES, READS AND TRANSLATIONS ARE ONE LIST IN THREE PLACES, and this
    /// is the test that says so. A leaf fetched and not declared is a topic
    /// nothing documents; a leaf declared and not fetched never arrives.
    /// `state` is the one declared leaf with no read behind it.
    #[test]
    fn leaves_are_the_reads_and_translations() {
        let mut expected: Vec<&str> = vec!["state"];
        expected.extend(READS.iter().map(|r| r.leaf));
        for t in crate::translate::TRANSLATIONS.iter() {
            assert!(READS.iter().any(|r| r.leaf == t.vendor_leaf), "{} translates {} which nothing reads", t.leaf, t.vendor_leaf);
            expected.push(t.leaf);
        }
        let mut declared: Vec<&str> = LEAVES.to_vec();
        expected.sort();
        declared.sort();
        assert_eq!(declared, expected);
    }

    /// AND THE DISPLAY READS THEM. `OS.SWITCH_BUS_READS` in
    /// `POD.THIN/OS/Network/switch-bus/switch-bus.js` maps each leaf to the
    /// action the store files it under, and DROPS a leaf the map does not name.
    /// The file is the root repository's; outside the monorepo the vendored
    /// fixture stands in, and inside it the two must agree. Each verbatim body must reach the display under its own leaf —
    /// switch-bus.js maps the `-vendor` leaves since the 2026-10-30 rename.
    #[test]
    fn leaves_are_read_by_the_display() {
        // The root's file when this crate sits in the monorepo; the vendored
        // copy (tests/fixtures/os/switch-bus.js) when it is built alone, so
        // standalone CI holds the same contract. In the monorepo the two must
        // agree on the map, or the fixture has drifted from the OS.
        let fixture = include_str!("../tests/fixtures/os/switch-bus.js");
        let reads_of = |text: &str| -> String {
            text.split_once("OS.SWITCH_BUS_READS = {")
                .and_then(|(_, rest)| rest.split_once("};"))
                .map(|(map, _)| map.to_string())
                .expect("switch-bus.js no longer declares OS.SWITCH_BUS_READS")
        };
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../../POD.THIN/OS/Network/switch-bus/switch-bus.js");
        let source = match std::fs::read_to_string(&root) {
            Ok(live) => {
                assert_eq!(
                    reads_of(&live),
                    reads_of(fixture),
                    "OS.SWITCH_BUS_READS in {} drifted from tests/fixtures/os/switch-bus.js — copy the OS file over the fixture",
                    root.display()
                );
                live
            }
            Err(_) => fixture.to_string(),
        };
        let map = source
            .split_once("OS.SWITCH_BUS_READS = {")
            .expect("switch-bus.js no longer declares OS.SWITCH_BUS_READS")
            .1;
        let map = map.split_once("};").expect("unterminated SWITCH_BUS_READS").0;

        for read in READS.iter() {
            assert!(
                map.contains(&format!("'{}'", read.leaf)),
                "the agent publishes `{}` and switch-bus.js drops it — add it to OS.SWITCH_BUS_READS",
                read.leaf
            );
        }
        // Everything the display maps must be something this agent publishes.
        for line in map.lines() {
            if let Some(leaf) = line.trim().strip_prefix('\'').and_then(|l| l.split('\'').next()) {
                assert!(LEAVES.contains(&leaf), "switch-bus.js reads `{leaf}`, which this agent never publishes");
            }
        }
    }

    /// Every declared leaf, not just the one the test above happened to pick —
    /// a leaf that parsed `unknown` would be a topic no family owns.
    #[test]
    fn every_leaf_parses() {
        for leaf in LEAVES {
            let topic = device_topic("10.201.100.184", leaf).unwrap();
            assert!(
                matches!(parse(&topic), ParsedTopic::Protocols { .. }),
                "{topic} is not in the Protocols family"
            );
        }
    }

    /// A raw dotted address would parse `unknown`; the sanitiser is what stops
    /// that, and this asserts the coercion rather than trusting it.
    #[test]
    fn a_dotted_address_is_coerced_not_rejected() {
        assert!(!is_segment("10.201.100.164"));
        assert!(device_topic("10.201.100.164", "poe").is_ok());
        // A host:port, which is how a stub or a non-default port arrives.
        assert_eq!(
            device_topic("127.0.0.1:18080", "state").unwrap(),
            "APK.audio/System/Protocols/netgear/Device/127_0_0_1_18080/state"
        );
    }

    /// A host that sanitises to nothing must not silently address the topic
    /// one level shorter — an empty level collapses a path.
    #[test]
    fn a_nameless_host_still_makes_a_legal_level() {
        let topic = device_topic("///", "state").unwrap();
        assert!(matches!(parse(&topic), ParsedTopic::Protocols { .. }));
    }

    #[test]
    fn the_envelope_carries_the_body_unmodified() {
        let body = json!({ "resp": { "respCode": 0 }, "portStatus": [1, 2, 3] });
        let wrapped = envelope("10.0.0.1", "STUB0000001", "ports-vendor", 1_757_000_000_000, body.clone());
        assert_eq!(wrapped["data"], body);
        assert_eq!(wrapped["host"], "10.0.0.1");
        assert_eq!(wrapped["device"], "STUB0000001");
        assert_eq!(wrapped["atMs"], 1_757_000_000_000i64);
    }

    #[test]
    fn the_wildcard_covers_a_real_topic() {
        assert_eq!(
            device_wildcard(),
            "APK.audio/System/Protocols/netgear/Device/+/+"
        );
    }

    /// A MAC key is coerced to a legal level, the same switch at a new address
    /// is the same topic.
    #[test]
    fn the_key_is_the_identity_not_the_address() {
        assert_eq!(
            device_topic("28:94:01:7C:04:94", "state").unwrap(),
            "APK.audio/System/Protocols/netgear/Device/28_94_01_7C_04_94/state"
        );
        let a = envelope("10.0.0.1", "STUB0000001", "poe", 0, json!({}));
        let b = envelope("10.0.0.99", "STUB0000001", "poe", 0, json!({}));
        assert_eq!(a["device"], b["device"]);
    }

    /// The ruling in `SWITCH_PORTS_ROW.md` as a test rather than as prose: this
    /// crate passes a vendor body through untouched, so it must not take the
    /// leaf name that promises a decoded row.
    #[test]
    fn the_pass_through_leaf_does_not_claim_the_decoded_name() {
        assert!(!LEAVES.contains(&"ports"), "{LEAVES:?}");
        assert!(LEAVES.contains(&"ports-vendor"), "{LEAVES:?}");
        for t in crate::translate::TRANSLATIONS.iter() {
            assert!(t.vendor_leaf.ends_with("-vendor"), "{} passes through under an unmarked name", t.vendor_leaf);
        }
    }
}
