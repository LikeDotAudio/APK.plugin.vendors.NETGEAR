// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! `netgear-cli` — one question to one Netgear M4350, answered as JSON on stdout.
//!
//! This binary is the wire for WRITES. Since PLAN-3316.01 step 6.5 the reads
//! behind WEB.OsApi's `/api/netgear/*` routes come off the bus, from
//! `netgear-agent`'s retained leaves composed into what this CLI would have
//! printed (`netgear_switches.py`, `COMMAND_LEAVES`); the one call still made
//! as a subprocess is `set`, through `run_cli()` there, logged and
//! human-confirmed. The SUBCOMMAND NAMES AND FLAG SPELLINGS BELOW ARE STILL A
//! PUBLIC CONTRACT: `COMMANDS` there mirrors this enum, `set`'s argv is built
//! in another language no compiler here checks, and the read subcommands'
//! output shapes are what that composition reproduces.
//!
//! The output contract is equally load-bearing:
//!   success -> pretty JSON on **stdout**, exit 0
//!   failure -> `{"error": "..."}` on **stderr**, exit 1
//! server.py (for `set`) reads stdout on 0 and parses stderr as JSON on non-zero. A
//! diagnostic printed to stdout would be handed to the browser as switch data.
//!
//! What this does NOT do: cache, retry, discover switches, or hold credentials.
//! One process, one login, one answer, exit. The inventory lives in
//! `PODS/POD.THIN/Softapps/HARDWARE_AND_NETWORK/NETWORK.Switch/SWITCH/config/switches.json` and the password
//! arrives on argv from whoever launched this.
//!
//! NOTHING HERE TOUCHES MQTT, and that is now a boundary rather than a gap.
//! The bus half of this crate is `netgear-agent` (`src/agent.rs`), a separate
//! binary with its own connection and its own credential rule. This one stays
//! a CLI because its subcommand surface is what `netgear_switches.py` calls;
//! a `--daemon` flag here would be a second program wearing its name.

use apkaudio_netgear::api;

use clap::{Args, Parser, Subcommand};
use serde_json::Value;
use std::process;

/// The three arguments every subcommand takes. Flattened rather than repeated
/// eleven times: the flags a caller types are identical either way, and one
/// definition is one place for `-H` to stay `-H`.
#[derive(Args)]
struct Access {
    #[arg(short = 'H', long)]
    host: String,
    #[arg(short, long)]
    username: String,
    #[arg(short, long)]
    password: String,
}

#[derive(Parser)]
#[command(name = "netgear-cli")]
#[command(about = "Netgear M4350 switch REST API client - outputs JSON")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Login and verify credentials
    Login {
        #[command(flatten)]
        access: Access,
    },
    /// Get device info (model, firmware, fans, sensors, cpu, memory)
    DeviceInfo {
        #[command(flatten)]
        access: Access,
    },
    /// Get port configuration
    Ports {
        #[command(flatten)]
        access: Access,
    },
    /// Get port descriptions and detailed status
    PortStatus {
        #[command(flatten)]
        access: Access,
    },
    /// Get neighbor table (LLDP + ARP MAC addresses)
    Neighbors {
        #[command(flatten)]
        access: Access,
    },
    /// Get PoE port status
    Poe {
        #[command(flatten)]
        access: Access,
    },
    /// Get LAG (Link Aggregation) configuration
    Lag {
        #[command(flatten)]
        access: Access,
    },
    /// Get VLAN definitions and per-port assignments
    Vlans {
        #[command(flatten)]
        access: Access,
    },
    /// Get QoS profile templates and port assignments
    Qos {
        #[command(flatten)]
        access: Access,
    },
    /// Get full running configuration (device + ports + poe + neighbors + lag)
    Config {
        #[command(flatten)]
        access: Access,
    },
    /// POST data to any API endpoint
    Set {
        #[command(flatten)]
        access: Access,
        /// API endpoint path (e.g. /api/v1/swcfg_port)
        #[arg(short, long)]
        endpoint: String,
        /// JSON body to send
        #[arg(short, long)]
        data: String,
    },
}

/// Port status is paged and the page size is not a detail: `pageSize=200` is
/// above the port count of every M4350 in the catalogue, so one page is the
/// whole switch. A smaller number would silently truncate the port table.
const PORT_STATUS: &str = "/api/v1/swcfg_ports_status?indexPage=1&pageSize=200";

/// The neighbour table is not bounded by port count — every MAC the switch has
/// learned is a row — so it asks for a page large enough that paging never
/// begins, the same number the upstream tool has always used.
const NEIGHBORS: &str = "/api/v1/neighbor?indexPage=1&pageSize=9999";

fn main() {
    let cli = Cli::parse();

    let result = match &cli.command {
        Commands::Login { access } => run_login(access),
        Commands::DeviceInfo { access } => run_get(access, "/api/v1/device_info"),
        Commands::Ports { access } => run_get(access, "/api/v1/swcfg_port"),
        Commands::PortStatus { access } => run_get(access, PORT_STATUS),
        Commands::Neighbors { access } => run_get(access, NEIGHBORS),
        Commands::Poe { access } => run_get(access, "/api/v1/swcfg_poe"),
        Commands::Lag { access } => run_get(access, "/api/v1/sw_lag_cfg"),
        Commands::Vlans { access } => run_vlans(access),
        Commands::Qos { access } => run_qos(access),
        Commands::Config { access } => run_config(access),
        Commands::Set {
            access,
            endpoint,
            data,
        } => run_post(access, endpoint, data),
    };

    if let Err(e) = result {
        eprintln!("{}", serde_json::json!({ "error": e }));
        process::exit(1);
    }
}

fn connect(access: &Access) -> Result<api::Client, String> {
    api::Client::login(&access.host, &access.username, &access.password)
}

fn print_json(value: &Value) {
    println!("{}", serde_json::to_string_pretty(value).unwrap());
}

fn run_login(access: &Access) -> Result<(), String> {
    let client = connect(access)?;
    let token = client.token();
    print_json(&serde_json::json!({
        "status": "ok",
        "host": access.host,
        "authenticated": true,
        // A prefix, never the token. This goes to stdout, which server.py
        // forwards to a browser; enough to tell two sessions apart and not
        // enough to reuse one.
        "token_preview": &token[..std::cmp::min(16, token.len())]
    }));
    Ok(())
}

/// Every read that is one endpoint and nothing else.
fn run_get(access: &Access, path: &str) -> Result<(), String> {
    let client = connect(access)?;
    print_json(&client.get(path)?);
    Ok(())
}

fn run_vlans(access: &Access) -> Result<(), String> {
    let client = connect(access)?;
    // A VLAN is only half a fact without the ports carrying it, and the two
    // live at different endpoints. Fetched together so the front end never
    // draws a profile list against a stale port table.
    print_json(&serde_json::json!({
        "host": access.host,
        "networks": client.get("/api/v1/profile/list")?,
        "port_status": client.get(PORT_STATUS)?
    }));
    Ok(())
}

fn run_qos(access: &Access) -> Result<(), String> {
    let client = connect(access)?;
    print_json(&serde_json::json!({
        "host": access.host,
        "profile_templates": client.get("/api/v1/profile")?,
        "networks": client.get("/api/v1/profile/list")?,
        "port_status": client.get(PORT_STATUS)?
    }));
    Ok(())
}

fn run_config(access: &Access) -> Result<(), String> {
    let client = connect(access)?;
    // Six requests on one login. This is what the front end asks for when it
    // wants the whole switch at once; each key holds exactly what the matching
    // subcommand would have printed on its own.
    print_json(&serde_json::json!({
        "host": access.host,
        "type": "full_config",
        "device_info": client.get("/api/v1/device_info")?,
        "port_config": client.get("/api/v1/swcfg_port")?,
        "port_status": client.get(PORT_STATUS)?,
        "neighbors": client.get(NEIGHBORS)?,
        "poe_config": client.get("/api/v1/swcfg_poe")?,
        "lag_config": client.get("/api/v1/sw_lag_cfg")?
    }));
    Ok(())
}

fn run_post(access: &Access, endpoint: &str, data: &str) -> Result<(), String> {
    // Parsed before the login, so a typo in the body costs nothing on the wire
    // and reports as a JSON error rather than an authentication one.
    let body: Value =
        serde_json::from_str(data).map_err(|e| format!("Invalid JSON data: {}", e))?;
    let client = connect(access)?;
    print_json(&client.post(endpoint, &body)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// THE CLI IS A CONTRACT WITH WEB.OsApi (2026-10-30 audit, NETGEAR #3):
    /// `netgear_switches.py`'s COMMANDS allow-list and `run_cli()` argv, copied
    /// into `tests/fixtures/osapi_cli_contract.json`. A renamed subcommand or
    /// flag fails here instead of at the human-confirmed write.
    #[test]
    fn the_cli_accepts_what_osapi_sends() {
        let text = include_str!("../tests/fixtures/osapi_cli_contract.json");
        let contract: Value = serde_json::from_str(text).expect("osapi_cli_contract.json is not JSON");
        let fill = |argv: &Value, command: &str| -> Vec<String> {
            let mut out = vec!["netgear-cli".to_string()];
            for word in argv.as_array().expect("argv is a list") {
                out.push(match word.as_str().unwrap() {
                    "<command>" => command.to_string(),
                    "<host>" => "10.0.0.1".into(),
                    "<user>" => "admin".into(),
                    "<secret>" => "pw".into(),
                    "<endpoint>" => "/api/v1/swcfg_poe".into(),
                    "<json>" => "{}".into(),
                    literal => literal.to_string(),
                });
            }
            out
        };
        let commands = contract["commands"].as_array().expect("commands");
        assert!(commands.len() >= 10);
        for command in commands {
            let command = command.as_str().unwrap();
            let argv = fill(&contract["read_argv"], command);
            if let Err(e) = Cli::try_parse_from(&argv) {
                panic!("WEB.OsApi sends {argv:?} and netgear-cli refuses it: {e}");
            }
        }
        let argv = fill(&contract["set_argv"], "set");
        match Cli::try_parse_from(&argv) {
            Ok(Cli { command: Commands::Set { endpoint, data, access } }) => {
                assert_eq!(endpoint, "/api/v1/swcfg_poe");
                assert_eq!(data, "{}");
                assert_eq!(access.host, "10.0.0.1");
            }
            Ok(_) => panic!("{argv:?} parsed as something other than set"),
            Err(e) => panic!("WEB.OsApi sends {argv:?} and netgear-cli refuses it: {e}"),
        }
    }
}
