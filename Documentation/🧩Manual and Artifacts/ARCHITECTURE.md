# PLUGIN.NETGEAR architecture

One library (`apkaudio_netgear`, `SRC/apkaudio-netgear`, a member of the `DISCOVERY.Engine/SRC`
workspace) and two binaries: `netgear-agent`, the read-only poller on the bus, and `netgear-cli`,
the one-shot CLI that also carries the only write.

← [Manual and Artifacts](INDEX.md) · [Repo README](../../README.md)

## Use

```sh
cd PODS/POD.THICK/DISCOVERY.Engine/SRC
cargo test -p apkaudio-netgear                                   # 13 tests
NETGEAR_PASSWORD=… cargo run -p apkaudio-netgear --bin netgear-agent -- -H 10.0.0.2 --once
cargo run -p apkaudio-netgear --example stub_switch              # a fake M4350
COMPOSE_PROFILES=switches APK_NETGEAR_HOST=10.0.0.2 NETGEAR_PASSWORD=… \
  docker compose -f PODS/POD.THICK/PLUGINS/PLUGIN.NETGEAR/Docker/docker-compose.yml up -d
```

## Files (`SRC/apkaudio-netgear/`)

| File | Role |
|---|---|
| `src/api.rs` | `api::Client`: login, `get`, `post`; `check_envelope` reads `resp.respCode`; 5 s connect, 15 s request timeouts |
| `src/publish.rs` | `READS` (endpoint → leaf), `LEAVES`, topic grammar (`Device/{device id}/{leaf}` via `topics::protocols`) and the `{host, device, leaf, at, data}` envelope; `reachable` / `unreachable` state bodies |
| `src/translate.rs` | `TRANSLATIONS`: `device`/`poe`/`neighbors` vendor bodies → APK documents (`netgear.<leaf>/1`); `identity_of` (serial, else MAC) → D2 device id |
| `tests/fixtures/m4350/` | M4350 envelopes the stub serves + the golden APK documents; `osapi_cli_contract.json` = WEB.OsApi's CLI surface |
| `src/agent.rs` | bin `netgear-agent` |
| `src/main.rs` | bin `netgear-cli`: `login`, `device-info`, `ports`, `port-status`, `neighbors`, `poe`, `lag`, `vlans`, `qos`, `config`, `set` |
| `src/self_test.rs` | module `netgear` self test, answered by the runner |
| `examples/stub_switch.rs` | an M4350 stand-in, including the 200-with-error answer |
| `config.ini` | compiled in, published by the runner; read by neither binary |

## netgear-agent flow

1. `main` hands `run` to `apk_plugin_runner::serve` (token `netgear`); `--once` skips the runner.
2. `run` refuses an empty `--host` and a missing `NETGEAR_PASSWORD`: `say_unavailable` publishes
   `AgentReport::unavailable(..).publications()` (`incoming/state = unavailable`, `incoming/detail`,
   retained, no will of its own) on an `apk_plugin_runner::session::Session`, and waits.
3. `identify` logs in and reads `device_info` until the switch names a serial or MAC; meanwhile
   `reachable: false` goes to `Device/netgear_<host>/state` on a will-less `locate` session, forgotten
   once the identity is known.
4. It opens the `agent` `Session` with the last will on `Device/{device}/state` (`reachable: false`).
5. Every `--interval` (30 s) `poll_once` logs in once and reads the eight `publish::READS`; each
   verbatim body is published retained under its leaf and, for `device-vendor`/`poe-vendor`/
   `neighbors-vendor`, the translated document under `device`/`poe`/`neighbors`; then `state`. A
   different serial at the same address exits 75 (restart rebinds).
   Each pass, and each 30 s slice of the wait, calls `apk_plugin_runner::tick()` (stall detection).

## Who reads it

WEB.OsApi's `netgear_switches.py` answers `/api/netgear/*` reads from these leaves
(`COMMAND_LEAVES`, composing `vlans`/`qos`/`config` the way the CLI does) and runs
`netgear-cli set` for the one logged write. The Switch softapp
(`Softapps/HARDWARE_AND_NETWORK/NETWORK.Switch`) draws them.
