# PLUGIN.NETGEAR contracts

← [Standards and Protocols](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

Every contract that this code keeps. Paths are under `SRC/apkaudio-netgear/`.

## MQTT topics

`APK.audio/System/Protocols/netgear/Device/{device id}/{leaf}`, retained. The device id comes from the serial, or else the base MAC, never the address (`src/publish.rs:29`). Envelope: `{host, device, leaf, at, data}`.

| Leaf | Content | Kept by |
|---|---|---|
| `state` | `reachable`; the only leaf for an unreachable switch; holds the last will | `src/publish.rs:98` |
| `device`, `poe`, `neighbors` | APK documents `netgear.device/1`, `netgear.poe/1`, `netgear.neighbors/1` | `src/translate.rs:38` |
| `device-vendor`, `poe-vendor`, `neighbors-vendor`, `ports-vendor` | vendor body, byte for byte | `src/publish.rs:72` |
| `ports-config`, `lag`, `networks`, `profile-templates` | vendor body | `src/publish.rs:72` |

A field that the switch did not send is `null`, never a default (`src/translate.rs`, header).

## Switch REST API

| Item | Value | Kept by |
|---|---|---|
| Login | `POST /api/v1/login`, then header `Session` | `src/api.rs:63` |
| Verdict | `resp.respCode` in the body, not the HTTP status | `src/api.rs` `check_envelope` |
| Timeouts | 5 s connect, 15 s request | `src/api.rs:32`, `:47` |
| Reads | `device_info`, `swcfg_ports_status`, `swcfg_port`, `swcfg_poe`, `neighbor`, `sw_lag_cfg`, `profile/list`, `profile` | `src/publish.rs:72` |

## Command line

```
netgear-agent -H|--host HOST [--once] [--interval 30] [--broker H] [--broker-port N]
netgear-cli login|device-info|ports|port-status|neighbors|poe|lag|vlans|qos|config|set
```

The subcommand names and flags are a contract with `OS/netgear_switches.py` of the web server (`src/main.rs:5`). The `set` command is the only write.

## Environment variables

| Name | Meaning | Kept by |
|---|---|---|
| `NETGEAR_USERNAME` or `SWITCH_USERNAME` | agent login | `src/agent.rs:103` |
| `NETGEAR_PASSWORD` or `SWITCH_PASSWORD` | agent password | `src/agent.rs:106` |
| `APK_NETGEAR_HOST` | the switch, read by compose | `Docker/docker-compose.yml` |

The agent takes credentials from the environment, never from the command line.

## Configuration keys (`config.ini`, `[netgear]`)

`raise` = `compose`, `enabled`, `topic_publish`. Neither binary reads the others.

## Shared runner contracts

The binary is built on `apk-plugin-runner` (the `APK.plugin.SDK` repository). The runner keeps these contracts for this module. File paths are those of the monorepo engine tree.

| Contract | Value | Kept by |
|---|---|---|
| Broker | `MQTT_HOST`, `MQTT_PORT`, `APK_MQTT_USERNAME`, `APK_MQTT_PASSWORD` | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:363` (usage text), `Docker/plugin-base.yml` |
| Config, retained | `APK.audio/System/Protocols/netgear/config` (the compiled-in `config.ini` as JSON), `/status` = `online`, `/host` on a broker the bench owns | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:181` |
| Last will, retained | `APK.audio/System/Protocols/netgear/incoming/state` = `unavailable` | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:36` |
| Tick | `APK.audio/System/Protocols/netgear/incoming/telemetry`: `uptime_s`, `pid`, `last_tick_age_s`, `image_rev`, `counters` | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:409` |
| API description | `APK.audio/System/Protocols/netgear/incoming/api` (retained); asked again on `APK.audio/System/Protocols/netgear/outgoing/api_get` | `DISCOVERY.Engine/SRC/RUNNER/src/api.rs:262`, `wire.rs:152` |
| Self test | `APK.audio/System/Protocols/netgear/outgoing/selftest` and `/outgoing/selftest_run`; the result comes back in the `incoming/` family | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:159`, `wire.rs:337` |
| Override | `APK_PLUGIN_CONFIG` = a `config.ini` file that replaces the compiled-in one | `DISCOVERY.Engine/SRC/RUNNER/src/group.rs:34` |
| Watchdog | `APK_PLUGIN_STALL_SECS` (default 120), `APK_PLUGIN_DRAIN_SECS` (default 8), `APK_POD` | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:369` |
| Command line | no arguments runs; `--help`, `--version` print and exit; anything else exits 2 | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:355` |
| Disable | `enabled = false` in the module section: the process idles and reports `stub`, "disabled in config" | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:446` |
| Health check | `apk-plugin-health` reads the file the tick writes | `DISCOVERY.Engine/Docker/plugin-base.yml` |
| Loopback telemetry | `GET /status` and `GET /telemetry` on `127.0.0.1:8204`; `APK_TELEMETRY_PORT` moves it, `0` turns it off | `SRC` `agent.toml` `[telemetry]`, `DISCOVERY.Engine/SRC/RUNNER/src/loopback.rs:53` |

*Part of APK.audio. MIT Licence.*
