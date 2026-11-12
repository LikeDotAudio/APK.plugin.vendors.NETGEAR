// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! `netgear-agent` — the half of this crate that talks to the DataBus.
//!
//! WHAT THIS OWNS. One long-lived process for one switch: a broker connection,
//! a poll interval, and the retained leaves under
//! `APK.audio/System/Protocols/netgear/Device/{device id}/`. It is the thing that
//! makes a switch port going down visible to a display that is not the Network
//! window — which is the whole of PLAN-365.01.
//!
//! WHAT IT MUST NOT DO. It must not speak HTTP to a switch itself: every read
//! goes through `api::Client`, the same one `netgear-cli` uses, for the reason
//! `api.rs`'s header gives. It must not WRITE to a switch — there is no `post`
//! on any path here and there must not be one; a port description, a VLAN
//! profile and a PoE toggle are outward-facing changes to hardware and they go
//! through `netgear_switches.py`'s push log where a human confirmed them.
//! And it must not be started by `netgear-cli` growing a `--daemon` flag: that
//! CLI's subcommand surface is a contract with `APK:OS/netgear_switches.py`,
//! and a long-lived mode inside it would be a second program wearing the
//! first one's name.
//!
//! CREDENTIALS COME FROM THE ENVIRONMENT, NEVER ARGV, and that is the one place
//! this deliberately disagrees with `netgear-cli`. The CLI is a subprocess that
//! lives for one login and takes `-p` from a caller that already holds the
//! password; a daemon's argv sits readable in `/proc/<pid>/cmdline` for as long
//! as it runs. `NETGEAR_USERNAME` / `NETGEAR_PASSWORD` are the spellings
//! `netgear_switches.py`'s `credentials()` already resolves, with `SWITCH_*`
//! read as the second spelling for the same reason it reads them.
//!
//! THE EXIT CODE IS ABOUT THE AGENT, NOT THE SWITCH. A switch that refuses a
//! login is a fact this process successfully published, so it exits 0 with
//! `reachable: false` on the bus. A missing credential under `--once` exits 1
//! the way `netgear-cli` does: `{"error": "..."}` on stderr. Under the plugin
//! runner it is a STATE, not a crash (measured 2026-10-25: an empty
//! NETGEAR_PASSWORD made the container restart every ~60 s, and the bus said
//! nothing): `incoming/state` = `unavailable` and `incoming/detail` says which
//! variable to set, retained, and the agent waits — a password arrives with
//! the next `up-stack`, which restarts the container anyway.
//!
//! IDENTITY IS THE SERIAL (2026-10-30 audit, NETGEAR #1). The agent logs in
//! and reads `device_info` before it opens its per-switch session: the
//! switch's serial (else base MAC) becomes the contract's D2 device id and the
//! topic key, and the last will is set on THAT `state`. Until a switch has ever
//! answered, its unreachability is said under its address (a location) on a
//! will-less session, and that topic is forgotten once the serial is known. A
//! different switch answering at the same address later is a different device:
//! the agent exits and is restarted to rebind, rather than file one switch's
//! tables under another's name.
//!
//! ONE PROCESS, ONE SWITCH. The inventory is not read here. Three switches are
//! three processes with three `--host` arguments, so an unreachable one cannot
//! stall the other two inside a shared loop, and so a supervisor can restart
//! exactly the one that died.

use apk_plugin_runner::session::Session;
use apk_plugin_runner::unkept::forget;
use apkaudio_contracts::agent_state::AgentReport;
use apkaudio_netgear::{api, publish, translate};
use clap::Parser;
use rumqttc::{Client, QoS};
use serde_json::Value;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Parser)]
#[command(name = "netgear-agent")]
#[command(about = "Publish one Netgear M4350's port, PoE and neighbour tables to the DataBus")]
struct Cli {
    /// The switch. An address, optionally `host:port`.
    #[arg(short = 'H', long)]
    host: String,

    /// Broker host for `--once`. Defaults to the runner's own answer
    /// (`apk_plugin_runner::broker_address()`, i.e. `MQTT_HOST`), so a bare
    /// run dials the same broker the supervised agent does.
    #[arg(long)]
    broker: Option<String>,

    /// Broker port for `--once`; defaults to `MQTT_PORT` the same way.
    #[arg(long)]
    broker_port: Option<u16>,

    /// Seconds between polls. Thirty rather than the display's five: this is a
    /// retained conclusion every subscriber shares, not six HTTP round trips
    /// per open tab.
    #[arg(long, default_value_t = 30)]
    interval: u64,

    /// Poll once and exit. What a cron line, a smoke test and a measurement
    /// harness want; the loop is what a bench wants.
    #[arg(long)]
    once: bool,
}

/// `(username, password)` for the fleet, or a reason there is none.
///
/// One account for every switch, which is what the inventory's shape already
/// assumes — there is no per-switch credential field in `switches.json`. Both
/// spellings are read for the same reason `netgear_switches.py` reads both.
/// A missing password is REPORTED, never defaulted: an agent that connected to
/// the broker and then failed every login would publish `reachable: false`
/// forever and blame the switch.
fn credentials() -> Result<(String, String), String> {
    let username = std::env::var("NETGEAR_USERNAME")
        .or_else(|_| std::env::var("SWITCH_USERNAME"))
        .unwrap_or_else(|_| "admin".to_string());
    let password = std::env::var("NETGEAR_PASSWORD")
        .or_else(|_| std::env::var("SWITCH_PASSWORD"))
        .map_err(|_| {
            "NETGEAR_PASSWORD is not set (SWITCH_PASSWORD is read too). A daemon \
             takes no password on argv; see the header."
                .to_string()
        })?;
    if password.is_empty() {
        return Err("NETGEAR_PASSWORD is set but empty".to_string());
    }
    Ok((username, password))
}

/// No credential, or no switch, under the runner: say so on the bus, retained, and wait —
/// never return, so the runner does not read a finished agent as a death.
///
/// THE WORDS ARE THE CONTRACT'S (RP-01). `AgentReport::unavailable` builds the
/// state word, the reason and the empty interface list, on both the
/// `Agent/{leaf}` and the `incoming/{leaf}` shapes; this file spells none of
/// them. NO LAST WILL HERE: the runner already holds the one will on
/// `incoming/state`, and a second session willing the same topic would race it.
/// The session is `apk_plugin_runner::session::Session`, drained with the
/// contract's paced backoff, not a fixed sleep.
fn say_unavailable(broker: &str, broker_port: u16, why: &str) -> ! {
    let text = format!("{why} — set it in the environment the stack is brought up from, then up-stack this plugin");
    // A fault this agent waits out rather than returns from: `failed` on the
    // loopback for as long as it waits (ROAD-3472).
    apk_plugin_runner::loopback::fatal(why.to_string());
    match AgentReport::unavailable(publish::PROTO, &text).and_then(|report| report.publications()) {
        Ok(publications) => {
            // The house session (unique id, broker credentials, paced backoff
            // on the drain thread) — no will: the runner holds that one.
            let client = Session::new(publish::PROTO, "unavailable").to(broker, broker_port).capacity(16).spawn_drained();
            for (topic, payload, retain) in publications {
                apk_plugin_runner::loopback::published(client.publish(topic, QoS::AtLeastOnce, retain, payload).is_ok());
            }
        }
        Err(e) => apk_plugin_runner::elog!(error, "❌ [NETGEAR] cannot build the unavailable report: {e}"),
    }
    loop {
        std::thread::sleep(Duration::from_secs(3600));
    }
}

/// The wait between polls, ticking as it goes. An `--interval` longer than the
/// runner's stall window is a slow poll, not a stalled agent, so the idle
/// stretch keeps the clock moving in slices; only the poll itself can stall.
fn idle(total: Duration) {
    const SLICE: Duration = Duration::from_secs(30);
    let mut left = total;
    while !left.is_zero() {
        let nap = left.min(SLICE);
        std::thread::sleep(nap);
        left -= nap;
        apk_plugin_runner::tick();
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// ON THE PLUGIN RUNNER since PLAN-3316.01 step 7: the runner owns the
/// module-level parts every plugin has — the retained `config`, the
/// `incoming/state` will, the `incoming/api` self-description and the self test
/// (`apkaudio_netgear::self_test`), which is what let the orchestrator's `REGISTRY` drop
/// `netgear`. The broker is then the runner's (`MQTT_HOST`/`MQTT_PORT`, as for
/// every plugin); `--broker`/`--broker-port` are read only by `--once`, which
/// stays a plain one-shot for cron lines and measurement and never starts the
/// runner. The per-switch will is on `Device/{device id}/state`.
fn main() {
    // This crate's own name and version into `incoming/api` (PLAN-3407.01).
    apk_plugin_runner::stamp!();
    let cli = Cli::parse();
    if cli.once {
        let (host, port) = apk_plugin_runner::broker_address();
        let broker = cli.broker.clone().unwrap_or(host);
        let port = cli.broker_port.unwrap_or(port);
        run(cli, &broker, port);
        return;
    }
    // The manifest compiled in (ROAD-3472): the runner serves `GET /status` /
    // `GET /telemetry` on 127.0.0.1:8204 — `running` until the switch first
    // answers, `serving` after.
    apk_plugin_runner::__declare_manifest!("agent.toml");
    apk_plugin_runner::serve(
        apk_plugin_runner::Plugin {
            token: "netgear",
            config_ini: include_str!("../config.ini"),
            self_test: apkaudio_netgear::self_test::self_test_json,
        },
        vec![("netgear-agent", Box::new(move |host: String, port: u16| run(cli, &host, port)))],
    )
}

fn run(cli: Cli, broker: &str, broker_port: u16) {
    // NO SWITCH, NO POLL. Compose passes `--host "${APK_NETGEAR_HOST:-}"`, so a
    // node that took the `switches` role without naming a switch hands us an
    // empty host. Polling "" would publish `Device/_/state reachable:false`
    // every interval -- a switch that does not exist, reported as down. It is
    // refused like a missing password: said once on the module's own state,
    // and the process waits rather than returning into a restart loop.
    if cli.host.trim().is_empty() {
        let why = "no switch to watch: --host is empty (set APK_NETGEAR_HOST)".to_string();
        apk_plugin_runner::elog!(error, "{}", serde_json::json!({ "error": why }));
        if cli.once {
            std::process::exit(1);
        }
        say_unavailable(broker, broker_port, &why);
    }

    let (username, password) = match credentials() {
        Ok(pair) => pair,
        Err(why) => {
            apk_plugin_runner::elog!(error, "{}", serde_json::json!({ "error": why }));
            if cli.once {
                std::process::exit(1);
            }
            say_unavailable(broker, broker_port, &why);
        }
    };

    eprintln!(
        "🔀 [NETGEAR] {} -> {}:{} {}",
        cli.host,
        broker,
        broker_port,
        apkaudio_contracts::broker_auth::describe()
    );

    // WHO IS AT THIS ADDRESS. Until the switch answers `device_info`, the only
    // thing said is `Device/{netgear:<host>}/state reachable:false`, on a
    // session with no will (a location, not a device).
    let located = translate::located_id(&cli.host);
    let mut locating: Option<Client> = None;
    let identity = loop {
        apk_plugin_runner::tick();
        match identify(&cli.host, &username, &password) {
            Ok(identity) => break identity,
            Err(why) => {
                apk_plugin_runner::elog!(error, "❌ [NETGEAR] {}: {why}", cli.host);
                let client = locating.get_or_insert_with(|| {
                    Session::new(publish::PROTO, "locate").to(broker, broker_port).capacity(8).spawn_drained()
                });
                send(client, &located, "state", publish::unreachable(&cli.host, &located, now_ms(), &why));
                if cli.once {
                    let _ = client.disconnect();
                    std::thread::sleep(Duration::from_millis(500));
                    return;
                }
                idle(Duration::from_secs(cli.interval.max(1)));
            }
        }
    };
    let device = identity.device_id(&cli.host);
    if let Some(client) = locating.take() {
        if let Ok(topic) = publish::device_topic(&located, "state") {
            forget(&client, topic); // the location view is retired: the switch has a name now
        }
        let _ = client.disconnect();
    }
    eprintln!("🪪 [NETGEAR] {} is {device}", cli.host);

    // The will names THIS switch, by identity. Three of these run side by side
    // (PLAN-959.01) and `Protocols/netgear/Agent/state` carries no switch, so a
    // will there would announce the whole fleet `unavailable` when the first
    // died. Client id: the session's own, unique per node and process.
    let mut session = Session::new(publish::PROTO, "agent").to(broker, broker_port).capacity(32);
    if let Ok(topic) = publish::device_topic(&device, "state") {
        let payload = publish::unreachable(&cli.host, &device, now_ms(), "last will: agent process exited").to_string();
        session = session.last_will(topic, payload);
    }
    let client = session.spawn_drained();

    loop {
        // STALL DETECTION (RP-09): one tick per poll pass arms the runner's
        // per-agent clock, so a login or read wedged longer than
        // APK_PLUGIN_STALL_SECS exits 75 and compose restarts the container.
        apk_plugin_runner::tick();
        if let Err(other) = poll_once(&client, &cli.host, &device, &identity, &username, &password) {
            apk_plugin_runner::elog!(warn, "🔁 [NETGEAR] {}: now answers as {other}, not {device} — exiting to rebind", cli.host);
            apk_plugin_runner::loopback::fatal(format!("{} now answers as {other}, not {device}", cli.host));
            let _ = client.disconnect();
            std::thread::sleep(Duration::from_millis(500));
            std::process::exit(75);
        }
        if cli.once {
            break;
        }
        idle(Duration::from_secs(cli.interval.max(1)));
    }

    // MEASURED, not assumed: `state` ends a `--once` run at `reachable: false`,
    // the LAST WILL firing rather than a clean goodbye — the process leaves
    // before DISCONNECT reaches the broker. The other leaves stay retained.
    let _ = client.disconnect();
    std::thread::sleep(Duration::from_millis(500));
}

/// One login and one `device_info` read: who the switch says it is.
fn identify(host: &str, username: &str, password: &str) -> Result<translate::SwitchIdentity, String> {
    let session = api::Client::login(host, username, password)?;
    let body = session.get(publish::READS[0].path)?;
    let identity = translate::identity_of(&body);
    if identity.is_known() {
        Ok(identity)
    } else {
        Err("device_info named no serial and no MAC — waiting for one rather than filing the switch by address".into())
    }
}

/// One login, eight reads, every leaf retained — `Err(other id)` when a
/// different switch now answers at this address.
///
/// A read that fails does NOT abort the tick: a switch that answers
/// `ports-vendor` and refuses `poe` is a switch with a licensing difference,
/// not a dead one. The failures land in `state`.
fn poll_once(
    client: &Client,
    host: &str,
    device: &str,
    identity: &translate::SwitchIdentity,
    username: &str,
    password: &str,
) -> Result<(), String> {
    let at = now_ms();

    let session = match api::Client::login(host, username, password) {
        Ok(session) => session,
        Err(why) => {
            apk_plugin_runner::elog!(error, "❌ [NETGEAR] {host}: {why}");
            send(client, device, "state", publish::unreachable(host, device, at, &why));
            return Ok(());
        }
    };

    let mut published: Vec<&str> = Vec::new();
    for read in publish::READS.iter() {
        match session.get(read.path) {
            Ok(body) => {
                if read.leaf == "device-vendor" {
                    let now = translate::identity_of(&body);
                    if now.is_known() && now != *identity {
                        return Err(now.device_id(host));
                    }
                }
                if let Some(t) = translate::for_vendor_leaf(read.leaf) {
                    send(client, device, t.leaf, publish::envelope(host, device, t.leaf, at, (t.translate)(&body)));
                    published.push(t.leaf);
                }
                send(client, device, read.leaf, publish::envelope(host, device, read.leaf, at, body));
                published.push(read.leaf);
            }
            Err(why) => apk_plugin_runner::elog!(warn, "⚠️  [NETGEAR] {host} {}: {why}", read.leaf),
        }
    }

    send(client, device, "state", publish::reachable(host, device, at, &published));

    // No `agent_state::AgentReport` here on purpose (PLAN-959.01): `state`
    // above is this agent's liveness, scoped to exactly this switch.
    Ok(())
}

/// Retained, always — see `publish.rs`'s header for why. A topic that cannot be
/// built is a programming error rather than a switch problem, so it is said out
/// loud instead of dropped.
fn send(client: &Client, device: &str, leaf: &str, payload: Value) {
    match publish::device_topic(device, leaf) {
        Ok(topic) => {
            apk_plugin_runner::loopback::published(client.publish(topic, QoS::AtLeastOnce, true, payload.to_string()).is_ok());
        }
        Err(e) => apk_plugin_runner::elog!(error, "❌ [NETGEAR] cannot address {device}/{leaf}: {e}"),
    }
}
