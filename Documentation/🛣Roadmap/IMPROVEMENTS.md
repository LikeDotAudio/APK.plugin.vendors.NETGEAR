# 🛣 Improvements — PLUGIN.NETGEAR (from the 2026-10-30 architecture audit)

What this repo should change to meet the standard, most valuable first. Source: [🔍Audits/ARCHITECTURE-AUDIT.md](../%F0%9F%94%8DAudits/ARCHITECTURE-AUDIT.md).
← [Roadmap](INDEX.md)

| # | Improvement | Category | Effort (S/M/L) | Evidence |
|---|---|---|---|---|
| 1 | Replace WEB.OsApi's `netgear-cli set` subprocess with a bus write (`outgoing/command` with confirm) handled by the agent. Waiting on PODS/POD.THIN/WEB.OsApi (handoff filed); the CLI-surface test half is delivered. | Testing & Contracts | M | `src/main.rs`; `tests/fixtures/osapi_cli_contract.json` |

Everything else delivered — see [🌍Publishing/DELIVERY.md](../%F0%9F%8C%8DPublishing/DELIVERY.md).
