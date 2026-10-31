// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! `netgear-agent` — the half of this crate that talks to the DataBus.
//!
//! WHAT THIS OWNS. One long-lived process for one switch: a broker connection,
//! a poll interval, and the five retained topics under
//! `APK.audio/System/Protocols/netgear/Device/{host}/`. It is the thing that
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
//! ONE PROCESS, ONE SWITCH. The inventory is not read here. Three switches are
//! three processes with three `--host` arguments, so an unreachable one cannot
//! stall the other two inside a shared loop, and so a supervisor can restart
//! exactly the one that died.

use apkaudio_contracts::agent_state::AgentReport;
use apkaudio_netgear::{api, publish};
use clap::Parser;
use rumqttc::{Client, LastWill, MqttOptions, QoS};
use serde_json::Value;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Paged above the port count of every M4350 in the catalogue, so one page is
/// the whole switch. The same two constants `main.rs` states its reasons for;
/// they are repeated rather than shared because they are the CLI's public
/// contract there and this binary's private choice here.
const PORT_STATUS: &str = "/api/v1/swcfg_ports_status?indexPage=1&pageSize=200";
const NEIGHBORS: &str = "/api/v1/neighbor?indexPage=1&pageSize=9999";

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
/// The session is drained by `broker_backoff::drain`, so a broker that is away
/// is retried on the contract's pacing, not a fixed sleep.
fn say_unavailable(broker: &str, broker_port: u16, why: &str) -> ! {
    let text = format!("{why} — set it in the environment the stack is brought up from, then up-stack this plugin");
    match AgentReport::unavailable(publish::PROTO, &text).and_then(|report| report.publications()) {
        Ok(publications) => {
            let mut options = MqttOptions::new(format!("apkaudio-netgear-unavailable-{}", std::process::id()), broker, broker_port);
            options.set_keep_alive(Duration::from_secs(30));
            if let Some((user, secret)) = apkaudio_contracts::broker_auth::credentials() {
                options.set_credentials(user, secret);
            }
            let (client, mut connection) = Client::new(options, 16);
            for (topic, payload, retain) in publications {
                let _ = client.publish(topic, QoS::AtLeastOnce, retain, payload);
            }
            // Never returns: the connection must be driven for anything to leave.
            apkaudio_contracts::broker_backoff::drain(
                publish::PROTO,
                connection.iter(),
                |e| matches!(e, rumqttc::ConnectionError::ConnectionRefused(_)),
                |_| {},
            );
        }
        Err(e) => eprintln!("❌ [NETGEAR] cannot build the unavailable report: {e}"),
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
/// runner. The per-switch will on `Device/{host}/state` below is unchanged.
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
        eprintln!("{}", serde_json::json!({ "error": why }));
        if cli.once {
            std::process::exit(1);
        }
        say_unavailable(broker, broker_port, &why);
    }

    let (username, password) = match credentials() {
        Ok(pair) => pair,
        Err(why) => {
            eprintln!("{}", serde_json::json!({ "error": why }));
            if cli.once {
                std::process::exit(1);
            }
            say_unavailable(broker, broker_port, &why);
        }
    };

    // The client id carries the switch, because three of these run side by side
    // and a shared id makes the broker disconnect two of them in a loop.
    let client_id = format!("apkaudio-netgear-{}", apkaudio_contracts::topics::sanitize_segment(&cli.host));
    let mut options = MqttOptions::new(client_id, broker, broker_port);
    options.set_keep_alive(Duration::from_secs(30));
    if let Some((user, secret)) = apkaudio_contracts::broker_auth::credentials() {
        options.set_credentials(user, secret);
    }
    // The will names THIS switch. Three of these run side by side against one
    // inventory (PLAN-959.01), and `agent_state::agent_topic` -- the shared
    // `Protocols/netgear/Agent/state` every one of them would otherwise build
    // -- carries no host, so a will there would announce the whole fleet
    // `unavailable` the moment the FIRST of the three died. `Device/{host}/state`
    // is where a failed login already publishes `reachable: false`; a will
    // that fires there says exactly the same thing, into a topic no sibling
    // agent ever writes.
    if let Ok(topic) = publish::device_topic(&cli.host, "state") {
        let payload = publish::unreachable(&cli.host, now_ms(), "last will: agent process exited")
            .to_string();
        options.set_last_will(LastWill::new(topic, payload, QoS::AtLeastOnce, true));
    }

    let (client, mut connection) = Client::new(options, 32);
    std::thread::spawn(move || {
        apkaudio_contracts::broker_backoff::drain(
            "netgear",
            connection.iter(),
            |e| matches!(e, rumqttc::ConnectionError::ConnectionRefused(_)),
            |_| {},
        );
    });

    eprintln!(
        "🔀 [NETGEAR] {} -> {}:{} {}",
        cli.host,
        broker,
        broker_port,
        apkaudio_contracts::broker_auth::describe()
    );

    loop {
        // STALL DETECTION (RP-09): one tick per poll pass arms the runner's
        // per-agent clock, so a login or read wedged longer than
        // APK_PLUGIN_STALL_SECS exits 75 and compose restarts the container.
        apk_plugin_runner::tick();
        poll_once(&client, &cli.host, &username, &password);
        if cli.once {
            break;
        }
        idle(Duration::from_secs(cli.interval.max(1)));
    }

    // MEASURED, not assumed: `Device/{host}/state` ends this run at
    // `reachable: false`, and that is the LAST WILL firing rather than a clean
    // goodbye. `disconnect()` queues behind the outgoing publishes so the
    // payloads do go out, but the process leaves before a DISCONNECT packet
    // reaches the broker, so the will is delivered. That is the honest answer
    // for both shapes: after a `--once` run nobody is asking this switch
    // anything, and after a killed daemon nobody is either. The switch's other
    // four leaves -- device, ports, poe, neighbors -- stay retained underneath;
    // only `state`, the one this switch's own liveness is read from, is
    // overwritten to say so.
    let _ = client.disconnect();
    std::thread::sleep(Duration::from_millis(500));
}

/// One login, four reads, five retained publishes.
///
/// A read that fails does NOT abort the tick: a switch that answers
/// `ports-vendor` and refuses `poe` is a switch with a licensing difference, not a dead one, and
/// dropping the three good tables because of the fourth is how a display goes
/// blank for a reason nobody can see. The failures land in `state`.
fn poll_once(client: &Client, host: &str, username: &str, password: &str) {
    let at = now_ms();

    let session = match api::Client::login(host, username, password) {
        Ok(session) => session,
        Err(why) => {
            eprintln!("❌ [NETGEAR] {host}: {why}");
            send(client, host, "state", publish::unreachable(host, at, &why));
            return;
        }
    };

    // EIGHT READS, ONE LOGIN, AND EVERY LEAF NAMED FOR ITS ENDPOINT.
    //
    // It was four, and the Network display reads eight — so four of the
    // display's tabs had no leaf to subscribe to and each fell back to spawning
    // a `netgear-cli` process and a fresh login per tab. PLAN-391.01 measured
    // that from the browser: the Ports tab, which is the one the window opens
    // on, still cost two POSTs, and every one of them is an empty panel behind
    // a five-second connect timeout when the switch is off. The four added here
    // cost nothing extra at the switch — they ride the login this loop already
    // holds. PLAN-792.01.
    //
    // THE LEAF IS NAMED FOR THE ENDPOINT AND NEVER FOR THE CLI SUBCOMMAND, and
    // `ports` is the case that forces the rule: `netgear-cli ports` is
    // `/api/v1/swcfg_port`, the port CONFIGURATION table, while the leaf the
    // agent already published is `/api/v1/swcfg_ports_status`. Two different
    // payloads, one obvious name; naming the new one `ports` is how the two get
    // swapped.
    let reads: [(&str, &str); 8] = [
        ("device", "/api/v1/device_info"),
        // `ports-vendor`, not `ports`: this crate republishes the M4350's body
        // verbatim, and `ports` is the leaf name reserved for the decoded row
        // described in `230_📐📡🤝 Standards and Protocols/SWITCH_PORTS_ROW.md`.
        ("ports-vendor", PORT_STATUS),
        ("ports-config", "/api/v1/swcfg_port"),
        ("poe", "/api/v1/swcfg_poe"),
        ("neighbors", NEIGHBORS),
        ("lag", "/api/v1/sw_lag_cfg"),
        // THE VLAN AND QoS TABS ARE COMPOSITIONS AND GET NO LEAF OF THEIR OWN.
        // `netgear-cli vlans` is `/api/v1/profile/list` + the port status table;
        // `qos` is `/api/v1/profile` + both of those. Publishing either as one
        // leaf would put `swcfg_ports_status` on the bus a SECOND time under a
        // second name — the exact collision the rule above exists to prevent —
        // so the two endpoints they add are published on their own and the
        // display composes what it draws. PLAN-792.01.
        ("networks", "/api/v1/profile/list"),
        ("profile-templates", "/api/v1/profile"),
    ];

    let mut published: Vec<&str> = Vec::new();
    for (leaf, path) in reads {
        match session.get(path) {
            Ok(body) => {
                send(client, host, leaf, publish::envelope(host, leaf, at, body));
                published.push(leaf);
            }
            Err(why) => eprintln!("⚠️  [NETGEAR] {host} {leaf}: {why}"),
        }
    }

    send(client, host, "state", publish::reachable(host, at, &published));

    // No `agent_state::AgentReport` here on purpose (PLAN-959.01): this agent
    // does not publish `Protocols/netgear/Agent/*` at all -- that shape is for
    // one process watching its own host, and three of these watch three
    // different remote ones while building the same topic. `state` above
    // already is this agent's liveness, host-scoped, for exactly this switch.
}

/// Retained, always — see `publish.rs`'s header for why. A topic that cannot be
/// built is a programming error rather than a switch problem, so it is said out
/// loud instead of dropped.
fn send(client: &Client, host: &str, leaf: &str, payload: Value) {
    match publish::device_topic(host, leaf) {
        Ok(topic) => {
            let _ = client.publish(topic, QoS::AtLeastOnce, true, payload.to_string());
        }
        Err(e) => eprintln!("❌ [NETGEAR] cannot address {host}/{leaf}: {e}"),
    }
}
