# PLUGIN.NETGEAR delivery

← [Publishing](INDEX.md) · [Repo README](../../README.md)

## Built

No Dockerfile here. `netgear-agent` and `netgear-cli` are compiled into the shared plugin image
`apk-plugins:local` from the `DISCOVERY.Engine/SRC` workspace:

```sh
docker build -f PODS/POD.THICK/DISCOVERY.Engine/Docker/Dockerfile --target plugins -t apk-plugins:local .
```

WEB.OsApi runs a host-built `netgear-cli` for `set` (it finds the binary through `cargo metadata`,
`cli_binary()` in `netgear_switches.py`).

## Tested

By hand: `cd PODS/POD.THICK/DISCOVERY.Engine/SRC && cargo test -p apkaudio-netgear` (19 tests, 2026-10-31; `leaves_are_read_by_the_display` reads
`PODS/POD.THIN/OS/Network/switch-bus/switch-bus.js`, or, outside the monorepo, the vendored `tests/fixtures/os/switch-bus.js`). The runner
answers `outgoing/selftest_run` for module `netgear`.

## Shipped

`Docker/docker-compose.yml` extends `plugin-bridge` and is `include:`d into compose project
`apk-audio`. `Plugin-NETGEAR` starts on a node whose roles include `switches`, with
`APK_NETGEAR_HOST` and `NETGEAR_PASSWORD` set in the environment it is brought up from. DockTor's
`PODS/POD.manager/MANAGER.Docktor/K8/up-stack.sh` rebuilds one stack. Output lands on the broker;
there is no live URL of its own.

## Not automated

* CI: `.github/workflows/ci.yml` runs the SDK's `plugin-ci.yml@sdk-v0.9` on push/PR — red on GitHub until the repository secret `APK_DEPS_TOKEN` is set (the crate links the private LIB.MAC_LOOKUP (`maclookup-v0.3.0`); the 2026-10-31 run fails `cargo test` at `could not read Username`) — needs owner. `sdk-v0.9` and `maclookup-v0.3.0` carry the runner `session` API, `Mac` and `plugin-volumes.yml`, so a standalone build is green locally; in the monorepo the engine `[patch]` resolves them to the checkout.
* One container per switch means copying the service by hand for a second switch.
* Credentials and host are set by hand; with neither, the container states `unavailable` and waits.

## Delivered from the 2026-10-30 audit

PLUGIN.NETGEAR is a plugin in the DISCOVERY.Engine plugin image (`Plugin-NETGEAR`, profile `switches`); its leaves are read by the OS switch-bus store and WEB.OsApi's `/api/netgear/*`.

- **Device tree keyed by identity, not IP (#1 / finding 5; SDK audit RP12)** — `src/agent.rs` reads `device_info` first; `translate::identity_of` takes the serial (placeholder serials refused via `apkaudio_contracts::identity`), else the base MAC, and the topic key is the contract's D2 id `Sighting::new("netgear", mac_or_host).serial(sn).device_id()` (`netgear:STUB0000001` → segment `netgear_STUB0000001`). `host` is an envelope field, plus `device`. Before the first answer only `state reachable:false` is said under the host-located id on a will-less session, forgotten once the serial is known; a different serial at the same address exits 75 to rebind. MQTT is now `apk_plugin_runner::session::Session` (agent with the per-switch retained will, `locate`, `unavailable`), unique client ids instead of `apkaudio-netgear-<host>`; forget via `unkept::forget`. Tests `identity_is_the_serial_then_the_mac`, `the_key_is_the_identity_not_the_address`. Consumers: OS `switch-bus.js` keys by envelope `host` (unaffected); WEB.OsApi `bus_readings.py` keys by topic segment — handoff filed (re-key by envelope `host`).
- **Vendor bodies translated into APK-owned leaves (#2 / finding 4)** — new `src/translate.rs`, one `TRANSLATIONS` table: `device` → `netgear.device/1`, `poe` → `netgear.poe/1` (state/priority/mode words, unknown codes kept as `*_code`, `power_w`/`limit_w` in watts), `neighbors` → `netgear.neighbors/1` (MACs spelled by `apkaudio_maclookup::Mac`); absent is `null`. The raw bodies now go out only under `device-vendor`, `poe-vendor`, `neighbors-vendor`. `publish::READS` is the one endpoint→leaf table; `LEAVES` is held to `READS`+`TRANSLATIONS` by a test. Golden test per collection against `tests/fixtures/m4350/*.json` (the M4350 envelope shapes NETWORK.Switch is written against), which `examples/stub_switch.rs` now serves too; `no_vendor_key_survives_translation`. `leaves_are_read_by_the_display` now fails loudly on a missing switch-bus.js, accepts the pre-rename leaf names until the OS adopts `-vendor` (handoff filed), and also fails when the display maps a leaf nobody publishes. `ports-config`, `lag`, `networks`, `profile-templates` stay verbatim (documented in `LEAVES`).
- **CLI surface pinned by a test (#3 / finding 6, test half)** — `tests/fixtures/osapi_cli_contract.json` copies WEB.OsApi `netgear_switches.py` COMMANDS and `run_cli()` argv; `src/main.rs` `the_cli_accepts_what_osapi_sends` parses every read and the `set` argv with clap. The bus-write replacement for the `netgear-cli set` subprocess is **Waiting on PODS/POD.THIN/WEB.OsApi (handoff filed)**.
- **Unread `inventory` key (#4 / finding 7; SDK audit RP04)** — already gone: removed in d87d037 (`config.ini` now explains there is no `inventory` key); verified in source.
- **CI pinned (#5)** — `.github/workflows/ci.yml` → `plugin-ci.yml@sdk-v0.5` (since re-pinned to `sdk-v0.7`).
- **Compose volumes (finding 8)** — the copied `apk-audio-logs`/`mac-lookup-cache` block is replaced by `include: ../../../DISCOVERY.Engine/Docker/plugin-volumes.yml`; `docker compose config -q` passes and resolves the same volumes. Kept by design: `extends: plugin-base.yml` by sibling path is the house plugin pattern (PRINCIPLES.md).
- **SDK audit RP09 tick per poll** — already done in d87d037 (`apk_plugin_runner::tick()` each pass and each 30 s idle slice); verified in source.
- **SDK audit RP01 say_unavailable without its own will** — already done in d87d037; now on a `Session` with no will (the runner holds the one on `incoming/state`).

Tested: `cd PODS/POD.THICK/DISCOVERY.Engine/SRC && cargo test -p apkaudio-netgear` → 19 passed; `examples/stub_switch` + `netgear-cli poe/device-info` served the fixture envelopes; `COMPOSE_PROFILES=switches docker compose -f PODS/POD.THICK/PLUGINS/PLUGIN.NETGEAR/Docker/docker-compose.yml config -q` OK. Standalone build needed the next SDK tag (runner `session`) and `maclookup-v0.3.0` (`Mac`) at the time; both are now pinned and published (last bullets).
- **Bus write instead of `netgear-cli set` (#3, second half)** — Kept by design: the owner settled the write host-side and human-confirmed in WEB.OsApi, netgear-agent read-only (W05 reply, OsApi `netgear_switches.py` header, LOOSE-web-osapi-server, 2026-10-30). The CLI surface is pinned on both sides (`tests/fixtures/osapi_cli_contract.json` here, OsApi `SRC/netgear_bus_test.py` reading it).
- **`PRE_RENAME` retired** — OS `switch-bus.js` now maps `device-vendor`/`poe-vendor`/`neighbors-vendor`, so `leaves_are_read_by_the_display` requires every published leaf by its own name. Verified: `cargo test -p apkaudio-netgear` 19 pass.
- **LIB.MAC_LOOKUP pinned by tag** — `apkaudio-maclookup` moved from `rev = "7ba39dd…"` to `tag = "maclookup-v0.2.0"` (published 2026-10-31), so a standalone build gets the shared multi-writer cache and the typed `Mac`; the workspace keeps resolving it through the engine `[patch]`. Verified: workspace `cargo test -p` and a standalone clean copy (no local `[patch]`, tags fetched from GitHub) both pass.
- **SDK pins at `sdk-v0.7`** — runner, contracts and `plugin-ci.yml` (the peer session's re-pin, carried in this commit). Verified 2026-10-31: `git archive HEAD` alone, `cargo test --all-targets` against GitHub — 18 + 1 pass (lib + the display-contract test on the vendored fixture); plugin-ci's compose step reproduced (`plugin-base.yml` + `plugin-volumes.yml` from `sdk-v0.7`, `docker compose config -q`) passes. On GitHub the CI is red on GitHub until the repository secret `APK_DEPS_TOKEN` is set (the crate links the private LIB.MAC_LOOKUP (`maclookup-v0.2.0`); the 2026-10-31 run fails `cargo test` at `could not read Username`) — needs owner.
- **Display contract runs standalone** — `tests/fixtures/os/switch-bus.js` is a copy of the OS file: `leaves_are_read_by_the_display` uses the root's `switch-bus.js` in the monorepo and FAILS if its `OS.SWITCH_BUS_READS` drifts from the fixture's, and uses the fixture alone in a standalone build. Verified: workspace and standalone clean-copy `cargo test` 18 + 1 pass; a deliberately drifted fixture fails with the drift message.
- **SDK `sdk-v0.9`** (PLAN-3432.01) — `SRC/apkaudio-netgear/Cargo.toml` takes the SDK at `tag = "sdk-v0.9"`; `.github/workflows/ci.yml` calls `plugin-ci.yml@sdk-v0.9`; LIB.MAC_LOOKUP at `maclookup-v0.3.0` (each released on `sdk-v0.9`). Verified 2026-10-31: the tree alone (`git archive`, no `.cargo` patch) against GitHub, `cargo test --workspace --locked` in `SRC/apkaudio-netgear` — 19 pass; one `apkaudio-contracts` in the lock.

## Delivered 2026-11-11 – 2026-11-12

From this repository's own commits (the commit message is the record):

- pin sdk-v2.4 and the providers re-released on it (ROAD-3731: contracts 2.4.0 published) (`28bbb53`)
- ROAD-3731: error/warn prints go through apk_plugin_runner::elog! (8 lines) so they reach System/Log/<token>/<level> (`ee56142`)

## Releases
- **Released `2.0.0`, tag `v2.0.0`** (2026-11-01, ROAD-3452, the owner's V2) — on `sdk-v2.0` (contracts 2.0.0); every manifest says 2.0.0; GitHub release `v2.0.0`.
