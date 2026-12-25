# PLUGIN.NETGEAR operator manual

← [Manual and Artifacts](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

This manual is in ASD-STE100 Simplified Technical English.

## Purpose

This plugin reads the tables of one NETGEAR M4350 switch and puts them on the bus. It reads ports, PoE and neighbours. The plugin never writes to the switch. A separate command-line tool has the one write.

## Before you start

- You must know the address of the switch.
- You must have a user name and a password for the switch.
- The broker must run on the node.
- Keep the password in the environment. Do not put it in a file in the repository.

## Start the plugin

1. Set `APK_NETGEAR_HOST`, `NETGEAR_USERNAME` and `NETGEAR_PASSWORD`.
2. Start the container:

```sh
COMPOSE_PROFILES=switches docker compose -f 'PODS/POD.THICK/PLUGINS/PLUGIN.NETGEAR/Docker/docker-compose.yml' up -d
```

3. Watch `APK.audio/System/Protocols/netgear/Device/#`.

Start one container for each switch.

## Screen description

The plugin has no screen of its own. The Switch softapp draws its tables. The picture shows the reference documents for PoE and for the device.

![Reference PoE and device documents from the test fixtures](../%F0%9F%93%B8Shots/documents.png)

The values are test data from a stub switch.

## Operate

### Read one switch once

1. Set the password variable.
2. Run `netgear-agent -H <address> --once`.

### Ask one question

1. Run `netgear-cli <verb>` with the access options. Verbs: `login`, `device-info`, `ports`, `port-status`, `neighbors`, `poe`, `lag`, `vlans`, `qos`, `config`.

### Test without a switch

1. Run `cargo run -p apkaudio-netgear --example stub_switch`.
2. Point the agent at the address that it prints.

### Change the switch

WARNING: `netgear-cli set` changes a live switch. The web server runs it only after a person confirms.

## Troubleshooting

| Problem | Cause | Action |
|---|---|---|
| `incoming/state` is `unavailable` | The password or the host is missing | Set the variable named in `incoming/detail` |
| `state` says `reachable: false` | The switch refused the login or does not answer | Check the address and the password |
| A login looks good but data is missing | The switch answers 200 with an error in `resp` | Read the log |
| The agent exits with code 75 | Another switch now answers at this address | Let the container restart |
| A port is missing | The switch has more ports than the page size | Report it; the page holds 200 ports |

## Limits

- One process reads one switch.
- The default poll interval is 30 seconds.
- `ports-config`, `lag`, `networks` and `profile-templates` hold the body of the vendor, without translation.

*Part of APK.audio. MIT Licence.*
