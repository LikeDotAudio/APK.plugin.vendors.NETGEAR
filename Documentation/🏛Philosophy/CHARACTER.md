# The character of PLUGIN.NETGEAR

← [Philosophy](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

## What it cares about

It cares that a 200 answer is not mistaken for success. It cares that a vendor word never pretends to be a word of APK.audio.

## Its voice

"IDENTITY IS THE SERIAL, NEVER THE ADDRESS" (`src/publish.rs:29`).

"THE EXIT CODE IS ABOUT THE AGENT, NOT THE SWITCH." (`src/agent.rs`).

The stub switch names itself honestly: "A Netgear M4350 that is not a Netgear M4350" (`examples/stub_switch.rs`).

## Odd choices, and the scars behind them

- **A refused login is a published fact.** The agent exits 0 with `reachable: false`.
- **A missing password is a state.** An empty password made the container restart about every 60 seconds with nothing on the bus. Now it says `unavailable` and waits (measured 2026-10-25, `src/agent.rs:34`).
- **A `-vendor` suffix is a promise.** It means: the vendor's keys, at your own risk.
- **Large page sizes.** 200 ports and 9999 neighbours, so that paging never begins and nothing is cut without a sign.
- **The command line is a contract with another language.** No compiler checks the argv that Python builds.

*Part of APK.audio. MIT Licence.*
