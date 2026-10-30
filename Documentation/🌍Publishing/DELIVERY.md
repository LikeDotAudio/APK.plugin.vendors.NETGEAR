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

By hand: `cargo test -p apkaudio-netgear` (13 tests; `leaves_are_read_by_the_display` reads
`PODS/POD.THIN/OS/Network/switch-bus/switch-bus.js`, so it needs the monorepo checkout). The runner
answers `outgoing/selftest_run` for module `netgear`.

## Shipped

`Docker/docker-compose.yml` extends `plugin-bridge` and is `include:`d into compose project
`apk-audio`. `Plugin-NETGEAR` starts on a node whose roles include `switches`, with
`APK_NETGEAR_HOST` and `NETGEAR_PASSWORD` set in the environment it is brought up from. DockTor's
`PODS/POD.manager/MANAGER.Docktor/K8/up-stack.sh` rebuilds one stack. Output lands on the broker;
there is no live URL of its own.

## Not automated

* No CI builds or tests it.
* One container per switch means copying the service by hand for a second switch.
* Credentials and host are set by hand; with neither, the container states `unavailable` and waits.
