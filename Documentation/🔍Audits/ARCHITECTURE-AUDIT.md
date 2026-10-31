# 🔍 Architecture audit — PLUGIN.NETGEAR (2026-10-30)

Audited against the APK.audio multi-repo architecture standard: coupling, boundaries, duplication, contracts.
← [Audits](INDEX.md) · Improvements: [🛣Roadmap/IMPROVEMENTS.md](../%F0%9F%9B%A3Roadmap/IMPROVEMENTS.md)

## Bounded context
Netgear M4350 switches over their REST API: `netgear-agent` (one container per switch, `Plugin-NETGEAR`) publishes port, PoE, neighbour, LAG and VLAN tables retained to the bus; `netgear-cli` is the one-shot CLI whose `set` is WEB.OsApi's human-confirmed write path. Rust 2024, ureq + rumqttc, ~1,540 lines in one crate `SRC/apkaudio-netgear`.

Sampled: every source file's header and public surface — `Cargo.toml`, `config.ini`, `src/{lib,api,main,agent,publish,self_test}.rs`, `examples/stub_switch.rs` — plus `Docker/docker-compose.yml` and `.github/workflows/ci.yml`.

## Context map
| Talks to | How (topic / endpoint / file / import) | Relationship |
|---|---|---|
| Netgear M4350 | REST over HTTP :80 (`/api/v1/login`, `device_info`, `swcfg_ports_status`, `swcfg_poe`, `neighbor`, …) in `src/api.rs` | Anti-Corruption Layer (partial) |
| MQTT bus | retained `APK.audio/System/Protocols/netgear/Device/{host}/{leaf}` for nine leaves (`src/publish.rs:70-80`) | Published Language |
| APK.plugin.SDK | `apk-plugin-runner`, `apkaudio-contracts` by `tag = "sdk-v0.5"` | Conformist (versioned) |
| APK.plugin.protocol.MAC_LOOKUP | git dep pinned by `rev` | Customer–Supplier |
| WEB.OsApi `netgear_switches.py` | runs `netgear-cli set` as a subprocess; CLI flag surface is the contract (`Cargo.toml` comments) | Supplier (CLI contract) |
| Softapps NETWORK.Switch | `switches.json` inventory path named in `config.ini` and docs, not read by code | — (documentation coupling) |
| DISCOVERY.Engine | compose `extends: ../../../DISCOVERY.Engine/Docker/plugin-base.yml` (`plugin-bridge`) | Customer–Supplier |

## Scorecard
| Category | Score (0–3) | Finding |
|---|---|---|
| Coupling & Cohesion | 2 | Code dependencies are versioned (SDK tag, MAC_LOOKUP rev); the compose `extends`/`include` of the engine's files is the house pattern (kept by design); the CLI write path is the owner's decision (kept by design), its surface pinned on both sides. MAC_LOOKUP still by `rev` until `maclookup-v0.2.0` is published (needs owner). |
| Boundary Integrity | 3 | All vendor HTTP is in `api.rs` behind one `Client`; `device`/`poe`/`neighbors` are translated in one table (`translate.rs`), verbatim bodies only under `-vendor` leaves; the tree is keyed by the D2 serial id. |
| Duplication Control | 3 | Topics, time, segments and agent state come from `apkaudio_contracts`; CLI and agent share one `api::Client`; WEB.OsApi's old poll is documented as the thing to retire. |
| Testing & Contracts | 3 | Topic-shape tests through the contracts grammar, golden translation tests, a self-test, a stub M4350, CI via SDK `plugin-ci.yml@sdk-v0.5`, and a fixture test of the CLI surface WEB.OsApi relies on. |
| Change management | 3 | Crate at 0.2.0, SDK and workflow pinned to `sdk-v0.5`; translated documents carry `schema: netgear.<leaf>/<n>`; pass-throughs carry `-vendor`. |
Score key: 3 meets the standard · 2 minor gaps · 1 significant gaps · 0 absent / violated.

## Findings
1. **Good — one wire path.** [SRC/apkaudio-netgear/Cargo.toml](../../SRC/apkaudio-netgear/Cargo.toml) explains that CLI and agent share `src/lib.rs` so both reach the switch through the same `api::Client`; [src/api.rs](../../SRC/apkaudio-netgear/src/api.rs) owns the "a 200 is not a success" `respCode` rule.
2. **Good — topics from the grammar.** [src/publish.rs](../../SRC/apkaudio-netgear/src/publish.rs) builds topics from `apkaudio_contracts::topics::{ROOT, sanitize_segment, is_segment}` (`:37`) and tests them by parsing (`:149`); `LEAVES` is held to the agent's reads table by a test.
3. **Good — graded without hardware.** [examples/stub_switch.rs](../../SRC/apkaudio-netgear/examples/stub_switch.rs) answers the five endpoints in the M4350 envelope.
4. **Good — CLI as contract, pinned both ways (kept by design).** The owner settled the switch write host-side and human-confirmed in WEB.OsApi, with netgear-agent read-only (OsApi `netgear_switches.py` header, LOOSE-web-osapi-server, 2026-10-30), so `netgear-cli set` stays the write path. Its surface is pinned here by `tests/fixtures/osapi_cli_contract.json` + `the_cli_accepts_what_osapi_sends`, and OsApi's `netgear_bus_test.py` reads the same fixture.
5. **Open — Needs owner: LIB.MAC_LOOKUP tag.** `apkaudio-maclookup` is pinned by `rev = 7ba39dd…`; repin to `tag = "maclookup-v0.2.0"` once the owner pushes LIB.MAC_LOOKUP and publishes the tag (standalone builds need it for `Mac`).

Delivered findings (vendor body on the bus, identity by IP, CLI test, config path, compose volumes, CI pin) moved to [🌍Publishing/DELIVERY.md](../%F0%9F%8C%8DPublishing/DELIVERY.md).
