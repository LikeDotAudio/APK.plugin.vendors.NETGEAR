# APK:plugin:NETGEAR

Netgear M4350 port, PoE and neighbour tables, one container per switch.

| | |
|---|---|
| **Recipe** | `Docker/docker-compose.yml` — no Dockerfile: it runs a binary from the shared plugin image built by `APK:plugins:Build` |
| **Source** | `SRC/` (this repository — https://github.com/LikeDotAudio/APK.plugin.vendors.NETGEAR.git) — crate `SRC/apkaudio-netgear`, bin `netgear-agent`; built by the shared plugin image |
| **Profile** | `switches` |
| **Talks to** | the broker only |

A real binary nothing ran; the web server polls the switches instead (`APK:OS/netgear_switches.py`). Moved into its own container by PLAN-3316.01.

---

*© 2026 — Written & Maintained by Anthony P. Kuzub. MIT Licence.*
