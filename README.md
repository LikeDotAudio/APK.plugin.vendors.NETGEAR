# APK:plugin:NETGEAR

**Documentation:** [Manual](Documentation/%F0%9F%A7%A9Manual%20and%20Artifacts/MANUAL.md) · [Contracts](Documentation/%F0%9F%A4%9DStandards%20and%20Protocols/CONTRACTS.md) · [Character](Documentation/%F0%9F%8F%9BPhilosophy/CHARACTER.md) · [Development ideas](Documentation/%F0%9F%92%A1Notes%20and%20Ideas/DEVELOPMENT-IDEAS.md)

Netgear M4350 port, PoE and neighbour tables on the bus, one container per switch — and the one-shot CLI that is the only other thing allowed to talk to the switch.

**Wiki:** [Documentation/README.md](Documentation/README.md) — principles, architecture, delivery.

| | |
|---|---|
| **Recipe** | `Docker/docker-compose.yml` — no Dockerfile: it runs a binary from the shared plugin image built by `PODS/POD.THICK/DISCOVERY.Engine/Docker/Dockerfile` (`target: plugins`), extending `plugin-bridge` in `DISCOVERY.Engine/Docker/plugin-base.yml` |
| **Source** | `SRC/` (this repository — https://github.com/LikeDotAudio/APK.plugin.vendors.NETGEAR.git) — crate `SRC/apkaudio-netgear` (lib `apkaudio_netgear`), a member of the `DISCOVERY.Engine/SRC` workspace; two bins, `netgear-agent` and `netgear-cli` |
| **Container** | `Plugin-NETGEAR`, command `netgear-agent --host ${APK_NETGEAR_HOST}` |
| **Profile** | `switches` — its own, not `vendors`: with no host set it has nothing to poll |
| **Network** | the default bridge (`plugin-bridge`); it makes unicast HTTP calls only |
| **Talks to** | the broker, and one switch's REST API on plain HTTP port 80 |
| **Bus token** | `netgear` |

## What it does

**`netgear-agent`** (`src/agent.rs`) — one long-lived process for one switch.
It first reads `device_info` to learn **who** the switch is (serial, else base
MAC → the contract's D2 id `netgear:<serial>`), then every 30 s logs in
(`api::Client`, `src/api.rs`) and reads eight endpoints. Each body goes out
**verbatim** under its leaf in an envelope `{host, device, leaf, at, data}`;
three of them are also **translated** into APK-owned documents
(`src/translate.rs`, golden-tested against `tests/fixtures/m4350/`):

| Leaf | Endpoint | `data` |
|---|---|---|
| `device` | `/api/v1/device_info` | `netgear.device/1`: name, model, serial, mac, firmware, uptime, poe_capable, cpu/memory %, temperatures, fans |
| `device-vendor` | `/api/v1/device_info` | the switch's own body |
| `ports-vendor` | `/api/v1/swcfg_ports_status` (one page of 200) | the switch's own body |
| `ports-config` | `/api/v1/swcfg_port` | the switch's own body |
| `poe` | `/api/v1/swcfg_poe` | `netgear.poe/1`: per port enabled, state word, power_w, class, limit_w, priority, mode |
| `poe-vendor` | `/api/v1/swcfg_poe` | the switch's own body |
| `neighbors` | `/api/v1/neighbor` | `netgear.neighbors/1`: port, mac, ip, hostname, source, remote_port, description |
| `neighbors-vendor` | `/api/v1/neighbor` | the switch's own body |
| `lag` | `/api/v1/sw_lag_cfg` | the switch's own body |
| `networks` | `/api/v1/profile/list` | the switch's own body |
| `profile-templates` | `/api/v1/profile` | the switch's own body |
| `state` | — | `reachable` true/false, with the leaves that were published this tick |

It never writes to a switch: there is no `post` on any agent path.

**`netgear-cli`** (`src/main.rs`) — one question to one switch, answered as JSON
on stdout (exit 0) or `{"error": …}` on stderr (exit 1). Subcommands: `login`,
`device-info`, `ports`, `port-status`, `neighbors`, `poe`, `lag`, `vlans`,
`qos`, `config`, `set`. The subcommand names and the `-H/-u/-p` flags are a
contract with `COMMANDS` in `PODS/POD.THIN/WEB.OsApi/SRC/netgear_switches.py`.
Since PLAN-3316.01 step 6.5 the web server reads switch state off the bus
(`WEB.OsApi/SRC/bus_readings.py`) and runs `netgear-cli` only for the one
logged write, `set` (switched off by `APKOS_NO_NETGEAR=1`).

## Topics

```
APK.audio/System/Protocols/netgear/Device/{device}/{leaf}   ← retained, one set per switch
```

`{device}` is the switch's D2 id (`Sighting::new("netgear", mac_or_host).serial(sn).device_id()`,
e.g. `netgear:STUB0000001`) through `sanitize_segment` → `netgear_STUB0000001`. **Never the
address**: a re-addressed switch stays the same device; the address is the envelope's `host`. Until
a switch has ever answered `device_info`, its `reachable: false` is said under
`Device/netgear_<host>/state` (a location) and that topic is forgotten once the serial is known; a
different switch answering at the same address later makes the agent exit (75) and rebind. The last
will is on `Device/{device}/state` (`reachable: false`), so a dead agent marks only its own switch
unreachable. A polling agent publishes nothing under `Protocols/netgear/Agent/*`; only a refused start (no password, no host) does, through `AgentReport::unavailable`.

Beside these, `apk-plugin-runner` publishes the module-level topics every plugin
has: the retained `config.ini`, `incoming/state` (with the last will),
`incoming/telemetry`, the retained `incoming/api` self-description and the self
test (`outgoing/selftest`, `outgoing/selftest_run`).

## Configuration

| What | Where |
|---|---|
| Switch | `--host` / `-H` (compose: `APK_NETGEAR_HOST`). One container per switch — copy the service with its own host |
| Credentials | `NETGEAR_USERNAME` (default `admin`) and `NETGEAR_PASSWORD`; `SWITCH_USERNAME` / `SWITCH_PASSWORD` are read as second spellings. **Never argv** for the agent |
| Broker | `MQTT_HOST` / `MQTT_PORT` from the runner; `--broker` / `--broker-port` are read only by `--once`, and default to the same `MQTT_HOST` / `MQTT_PORT` (`apk_plugin_runner::broker_address()`) |
| Interval | `--interval` seconds, default 30 |
| Inventory | `PODS/POD.THIN/Softapps/HARDWARE_AND_NETWORK/NETWORK.Switch/SWITCH/config/switches.json` — read by neither binary; it is the answer to "which switches?", and is named here rather than in `config.ini`, where an unread key would be published as a claim |

`SRC/apkaudio-netgear/config.ini` is read by neither binary either: it is compiled
into the agent and published by the runner as the module's description
(`[netgear]`, `topic_publish = APK.audio/System/Protocols/netgear/Device/#`).
**Do not rename the crate folder** — `apkaudio-netgear` is what makes the
orchestrator read it as a module rather than a vendor group.

No password, or an empty `--host` (`APK_NETGEAR_HOST` unset), is a **state, not a crash**: the agent publishes
`agent_state::AgentReport::unavailable` — `incoming/state = unavailable` with
`incoming/detail` naming the variable to set (and the same on `Agent/*`),
retained — on a session drained by `broker_backoff::drain`, sets no will of its
own (the runner owns the `incoming/state` will), and waits. Under `--once` it
exits 1 instead.

Every poll pass calls `apk_plugin_runner::tick()`, and so does every 30 s slice
of the wait between passes, so the runner's stall clock is armed: a login or
read that hangs past `APK_PLUGIN_STALL_SECS` (120 s) exits 75 and the container
restarts.

## Build, run, test

```sh
# from PODS/POD.THICK/DISCOVERY.Engine/SRC
cargo test -p apkaudio-netgear                 # 13 tests (2026-10-30)
cargo run -p apkaudio-netgear --bin netgear-agent -- --help
NETGEAR_PASSWORD=… cargo run -p apkaudio-netgear --bin netgear-agent -- -H 10.0.0.2 --once
cargo run -p apkaudio-netgear --example stub_switch   # a fake M4350 to grade the agent against

# the container
COMPOSE_PROFILES=switches APK_NETGEAR_HOST=10.0.0.2 \
  docker compose -f PODS/POD.THICK/PLUGINS/PLUGIN.NETGEAR/Docker/docker-compose.yml up -d --build
```

## Philosophy

- **A 200 is not a success.** The M4350 answers a wrong password with HTTP 200
  and `respCode: 1`; `check_envelope` reads the verdict from the body
  (`src/api.rs`), and `examples/stub_switch.rs` exists so the fixture can commit
  that defect on purpose.
- **One path to the wire.** Both binaries reach the switch through the same
  `api::Client` (`src/lib.rs`, `src/api.rs`); a second HTTP path would be a
  second place to get the envelope wrong.
- **A frame may not write to hardware — and neither may the agent.** The agent
  only reads; the one write is `netgear-cli set`, run by WEB.OsApi behind its
  logged push (`src/agent.rs` header, `netgear_switches.py`).
- **Translate the vendor's words, or say they are the vendor's.** `device`,
  `poe` and `neighbors` are APK-owned documents (`src/translate.rs`, one table);
  a verbatim body goes out only under a `-vendor` leaf or one of the four still
  unsuffixed config leaves (`src/publish.rs` `LEAVES`).
- **Unreachable is a published fact, not an error.** A refused login or dead
  switch is `state = {reachable: false}`; the will on that same topic covers a
  dead agent (`src/agent.rs`).
- **Refusal over fabrication.** A missing password is reported, never
  defaulted — an agent that guessed would publish `reachable: false` forever and
  blame the switch (`credentials()` in `src/agent.rs`).
- **One process, one switch.** An unreachable switch cannot stall another, and a
  supervisor restarts exactly the one that died (`src/agent.rs` header; compose).
- **Topics are built, not typed.** Every topic comes from `apkaudio-contracts`
  and the tests assert it parses (`src/publish.rs`).
- **Secrets stay off argv** for anything long-lived: `/proc/<pid>/cmdline` is
  readable for as long as the daemon runs (`src/agent.rs`).

Note, against the doctrine "nothing unverified for 5 min is trusted": the switch
leaves here are **retained**, so a reader must judge age from `at` itself
(`bus_readings.py` treats three missed polls as stale).

---

*© 2026 — Written & Maintained by Anthony P. Kuzub. MIT Licence.*

<!-- wiki:smoke -->
**Smoke test** — ✅ PASS 2/2 since 2026-10-30 12:51 EDT — [results](Documentation/%F0%9F%A7%A9Manual%20and%20Artifacts/SMOKE.md)
<!-- /wiki:smoke -->
