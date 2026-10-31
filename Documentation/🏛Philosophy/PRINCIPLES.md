# Principles PLUGIN.NETGEAR keeps

Each rule is pointed at the code that keeps it; where the code bends one, it says so. Ecosystem
rules live in the root: [A frame may not write to hardware](../../../../../../Documentation/%F0%9F%8F%9BPhilosophy/Doctrine/readme.A%20frame%20may%20not%20write%20to%20hardware.md),
[Refusal over fabrication](../../../../../../Documentation/%F0%9F%8F%9BPhilosophy/Doctrine/readme.Refusal%20over%20fabrication.md),
[Doctrine](../../../../../../Documentation/%F0%9F%8F%9BPhilosophy/Doctrine/readme.Doctrine.md).

← [Philosophy](INDEX.md) · [Repo README](../../README.md)

| Principle | Kept by |
|---|---|
| **A 200 is not a success.** The M4350 answers a wrong password with HTTP 200 and `respCode: 1`; the verdict is read from the body. | `check_envelope`, [`api.rs:179`](../../SRC/apkaudio-netgear/src/api.rs); `examples/stub_switch.rs` commits that defect on purpose. |
| **One path to the wire.** Both binaries reach the switch through the same `api::Client`. | [`lib.rs`](../../SRC/apkaudio-netgear/src/lib.rs) header; [`api.rs`](../../SRC/apkaudio-netgear/src/api.rs). |
| **The agent never writes to hardware.** No agent path calls `post`; the one write is `netgear-cli set`, run by WEB.OsApi behind its logged, human-confirmed push. | `post` exists only for the CLI, [`api.rs:122`](../../SRC/apkaudio-netgear/src/api.rs); [`agent.rs`](../../SRC/apkaudio-netgear/src/agent.rs) header. |
| **Translate the vendor's words, or say they are the vendor's.** `device`, `poe`, `neighbors` carry APK-owned documents built by one table; a verbatim body goes out only under a `-vendor` leaf (or the four config leaves still verbatim, named in `LEAVES`' doc). | [`translate.rs`](../../SRC/apkaudio-netgear/src/translate.rs) `TRANSLATIONS` + golden tests; `the_pass_through_leaf_does_not_claim_the_decoded_name`. |
| **Identity is the serial, never the address.** The device tree is keyed by the contract's D2 id from `device_info` (serial, else MAC); `host` is a field. | `translate::identity_of`, `publish::device_topic`; tests `identity_is_the_serial_then_the_mac`, `the_key_is_the_identity_not_the_address`. |
| **The CLI surface is a tested contract.** WEB.OsApi's COMMANDS allow-list and argv are a fixture; a renamed flag fails `cargo test`. | `tests/fixtures/osapi_cli_contract.json`; `main.rs` `the_cli_accepts_what_osapi_sends`. |
| **The compose file extends the engine's base service** (`../../../DISCOVERY.Engine/Docker/plugin-base.yml`) and includes its `plugin-volumes.yml`. Kept by design: the house plugin pattern — one base service, one volume declaration, owned by the engine; DockTor's plugin-includes check holds the pairing. | `Docker/docker-compose.yml`. |
| **Unreachable is a published fact.** A refused login or dead switch is `state = {reachable: false}`; the last will on that same per-switch topic covers a dead agent, so one death never marks the fleet down. | `poll_once`, [`agent.rs:301`](../../SRC/apkaudio-netgear/src/agent.rs); the will in `run`. |
| **Refusal over fabrication.** A missing password is reported, never defaulted; an empty `--host` is refused rather than polled as switch `_` (LOOSE-netgear-compose). Both are said with `AgentReport::unavailable` on `incoming/state` + `incoming/detail`, retained, and the process waits instead of returning into a restart loop. | `credentials`, `agent.rs:97`; the host guard, `agent.rs:209`; `say_unavailable`, `agent.rs:124`. |
| **One process, one switch.** An unreachable switch cannot stall another; Docker restarts exactly the one that died. | [`agent.rs`](../../SRC/apkaudio-netgear/src/agent.rs) header; one compose service per switch. |
| **Topics are built, not typed.** Every topic comes from `apkaudio-contracts` and the tests assert it parses. | `device_topic`, [`publish.rs:85`](../../SRC/apkaudio-netgear/src/publish.rs). |
| **Secrets stay off argv** for anything long-lived — `/proc/<pid>/cmdline` is readable while the daemon runs. | `credentials` reads only the environment, `agent.rs:97`. |

| **The switch write is the host's, by owner decision.** `netgear-agent` never writes; `netgear-cli set` is the one write path, run by WEB.OsApi after a person confirms; the CLI flags it uses are a contract pinned by a shared fixture. | `src/main.rs` `the_cli_accepts_what_osapi_sends`; `tests/fixtures/osapi_cli_contract.json` |

## Where the code bends a rule

* **Nothing unverified for 5 min is trusted.** The switch leaves are *retained*, so a stopped agent
  leaves its last tables on the bus; a reader judges age from the envelope's `at`
  (WEB.OsApi's `bus_readings.py` treats three missed polls as stale).
* `netgear-cli` takes its password on argv (`-p`). It is a one-shot process, so the exposure is the
  length of one call, but it is argv.
