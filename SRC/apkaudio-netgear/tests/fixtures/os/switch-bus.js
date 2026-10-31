// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
/* What the switches said, kept by the shell so a window that opens later is
   told it.

   `apkaudio-netgear` publishes RETAINED leaves per switch under
   `{ROOT}/System/Protocols/netgear/Device/{serial}/` — `state`, the
   `-vendor` bodies, and the APK documents (the table below names which). Retained means the broker replays them the
   moment the shell subscribes, which is at boot, which is BEFORE the Network
   window exists. A display that subscribed for itself when it opened would
   therefore get nothing at all until the agent's next poll thirty seconds
   later, and would spend that time doing exactly what this file is here to
   stop: asking the switch over HTTP.

   So the shell keeps them. Same reason and same shape as Re-Cycle's arm
   switches, the signal generators' settings and the Mixer's faders — see
   DataBus/deliver, which calls all four for one paragraph each. The rule those
   three state is the rule here: a retained leaf is a conclusion the bench has
   already reached, and the shell is what holds the bench's conclusions.

   THIS FILE HOLDS NO CLIENT AND PUBLISHES NOTHING. It is a reader. A write to
   a switch is a POST through
   APK:PODS/POD:APK_THIN/APK:web:Frontend-Assets/SRC/APK:OS/server.py's `/api/netgear/*` routes,
   where it is confirmed and logged, and putting a publish here would be a
   second way to change a switch with no push log behind it.

   THAT PARAGRAPH IS NOW A STANDING DECISION AND NOT THIS FILE'S OPINION.
   `APK:Documentation/002_🏛⚖📜 Philosophy/Doctrine/readme.A frame may not write to
   hardware.md` promotes it: a widget may read anything and may write to the
   bus, but may not be the last thing between a person and a change to somebody
   else's hardware, because the diff, the simulated-switch warning and the push
   log are properties of a PAGE and cannot be properties of a widget. Read it
   before giving any frame an editable field that reaches an instrument — it
   also states what would change the ruling, which is a confirmed-write path the
   shell owns and a widget only declares. PLAN-821.01.

   KEYED BY THE HOST IN THE PAYLOAD, NOT BY THE TOPIC LEVEL. `10.201.100.164`
   is not a legal topic level, so the agent coerces it to `10_201_100_164`
   (publish.rs, `sanitize_segment`). Reversing that coercion here would be a
   second implementation of it, drifting from the Rust the first time either
   side changed — and it cannot be reversed anyway, because `_` stands for any
   character. Every envelope carries `host` unmodified, so that is the key. The
   topic level is kept beside it only for the case where the payload does not
   parse at all. */

OS.SWITCH_BUS_ROOT = `${globalThis.APKContracts.Topics.protocols.topic({ proto: 'netgear', path: ['Device'] })}/`;

/* The leaves the agent publishes, and the read each one answers for the Network
   display.

   THE NAMES DO NOT LINE UP, AND THAT IS THE TRAP THIS TABLE EXISTS FOR. The
   agent's `ports-vendor` leaf carries `/api/v1/swcfg_ports_status`, which is
   `netgear-cli port-status` — NOT `netgear-cli ports`, which is
   `/api/v1/swcfg_port` and is a different table with different fields. Mapping
   these two by name would put the status table where the config table belongs
   and every renderer downstream would read fields that are not there.

   THE LEAF IS `ports-vendor` AND NOT `ports` FOR A SECOND REASON, which
   PLAN-759.01 found and `230_📐📡🤝 Standards and Protocols/SWITCH_PORTS_ROW.md`
   rules on: `ports` names a DECODED row — the one `apkaudio-trendnet` builds
   out of MIB-II, whose every key is a name that repository chose — and what
   lands on this leaf is NETGEAR's own body, whose keys NETGEAR chose. A
   renderer written against one cannot read the other, so the two do not share
   a name.

   `ports` (swcfg_port), `vlans`, `lag` and `qos` are on NO leaf: the agent
   reads four tables and the display reads eight. Those four stay on HTTP, and
   `switchBusRead` returning null for them is what sends them there. */
/* LEAF -> the action name the store files it under, and the two sides of this
   map live in two languages. `publish.rs`'s `LEAVES` is the Rust half; a leaf
   added there and not here lands on the bus and is dropped by `switchBusApply`
   below, silently, because a leaf nothing reads is deliberately kept out of the
   store. The cross-language checker that used to hold the pair was deleted with
   its folder on 2026-09-10; `leaves_are_read_by_the_display` in the netgear
   crate's own tests reads THIS FILE and is what holds it now. PLAN-792.01.

   FOUR OF THESE ARE NEW AND THREE OF THEM HAVE NO RENDERER YET. The agent took
   four reads per login and the display reads eight, so four tabs had no leaf to
   subscribe to and each spawned a `netgear-cli` process and a fresh login of
   its own — an empty panel behind a five-second connect timeout whenever the
   switch is off (PLAN-391.01 measured it from the browser). The leaves exist
   now and the store carries them; moving each tab off its POST is the tab's
   own change and is not this one.

   `vlans` and `qos` are COMPOSITIONS and are absent on purpose: the CLI builds
   each from `networks`/`profile-templates` plus the port status table, so a
   leaf for either would republish `port-status` under a second name.

   `device`, `poe` AND `neighbors` ARE NOT READ HERE, and their `-vendor` twins
   are. Since the 2026-10-30 audit the agent publishes an APK-owned document
   (`netgear.<leaf>/1`, PLUGIN.NETGEAR `translate.rs`) on each plain name and
   moved NETGEAR's verbatim body to `<leaf>-vendor`. Every renderer behind
   these actions is written against the vendor body, so the vendor leaf is
   what fills them; filing the APK document under the same action would
   overwrite that body with one whose keys the renderers do not know. A
   renderer that moves to the APK document maps the plain leaf to an action
   of its own. The tree is keyed by the switch's serial now, not its address;
   the store is keyed by `payload.host` (above), so that changed nothing here. */
/* THE VERSION OF THIS STORE'S API — switchBusRead / switchBusState /
   switchBusWatch — that NETWORK.Switch's js/bus.js reads (its CONTRACTS.md
   "OS.switchBus — the shell store, v1"). A reader that speaks another major
   falls back to HTTP; bump it only when one of those three changes shape. */
OS.switchBusVersion = 1;

OS.SWITCH_BUS_READS = {
    'device-vendor': 'device-info',
    'ports-vendor': 'port-status',
    'ports-config': 'ports',
    'poe-vendor': 'poe',
    'neighbors-vendor': 'neighbors',
    'lag': 'lag',
    'networks': 'networks',
    'profile-templates': 'profile-templates'
};

/* host -> { reads: {action: {data, atMs, at}}, state: {...}, segment, at } */
OS.switchBusHosts = OS.switchBusHosts || {};

/* Everything watching for a leaf to land. A set rather than a slot, for the
   reason DataBus/subscribe gives at length: two Network windows on one bench
   must both be told, and the second must not silently take the first's seat. */
OS.switchBusSeats = OS.switchBusSeats || new Set();

/* Watch, and stop watching. The unwatch is handed back so a caller keeps no
   reference of its own. */
OS.switchBusWatch = function (fn) {
    if (typeof fn !== 'function') return function () {};
    OS.switchBusSeats.add(fn);
    return function () { OS.switchBusSeats.delete(fn); };
};

OS.switchBusRecord = function (host) {
    if (!OS.switchBusHosts[host]) {
        OS.switchBusHosts[host] = { host: host, segment: '', reads: {}, state: null, at: 0 };
    }
    return OS.switchBusHosts[host];
};

OS.switchBusIngest = function (topic, raw) {
    /* The cheap rejection first — almost nothing on this bus is a switch, and
       saying so should cost one indexOf. */
    if (!topic || topic.indexOf(OS.SWITCH_BUS_ROOT) !== 0) return;

    const tail = topic.slice(OS.SWITCH_BUS_ROOT.length).split('/');
    if (tail.length !== 2) return;
    const segment = tail[0];
    const leaf = tail[1];

    /* An empty retained payload is how a topic is CLEARED. Nothing is recorded
       for it: a leaf that has been withdrawn is not a leaf whose last value is
       still true. */
    const body = raw === undefined || raw === null ? '' : String(raw);
    if (!body.trim()) return;

    let payload;
    try {
        payload = JSON.parse(body);
    } catch (err) {
        /* Reported rather than swallowed: a leaf that does not parse is an
           agent fault, and the display would otherwise silently fall back to
           HTTP forever with nobody able to say why. */
        console.warn(`[APK:OS] switch bus: ${topic} did not parse`, err);
        return;
    }
    if (!payload || typeof payload !== 'object') return;

    const host = String(payload.host || segment);
    const record = OS.switchBusRecord(host);
    record.segment = segment;
    const atMs = Number(payload.atMs) || 0;
    if (atMs > record.at) record.at = atMs;

    if (leaf === 'state') {
        record.state = {
            reachable: payload.reachable === true,
            error: payload.error || '',
            published: Array.isArray(payload.published) ? payload.published : [],
            atMs: atMs,
            at: payload.at || ''
        };
    } else {
        const action = OS.SWITCH_BUS_READS[leaf];
        /* A leaf nothing reads is kept out of the store rather than kept and
           ignored — the store is what a display renders from, and a shape no
           renderer knows is a shape that would be drawn wrong the day somebody
           iterated it. */
        if (!action) return;
        record.reads[action] = { data: payload.data, atMs: atMs, at: payload.at || '' };
    }

    OS.switchBusSeats.forEach(function (fn) {
        try {
            fn(host, leaf, record);
        } catch (err) {
            /* One pane's broken paint must not cost the pane beside it the
               message — the same rule notifyTopicWatchers keeps. */
            console.error('[APK:OS] switch bus watcher failed:', err);
        }
    });
};

/* The last thing this switch said for one read, or null.

   NULL IS THE ANSWER THAT MATTERS. It means the bus has nothing — no agent
   running, a switch this agent has never reached, or one of the four reads no
   leaf carries — and it is what tells the caller to go to HTTP. An empty object
   would read as "the switch answered with nothing", which is a different and
   much worse claim. */
OS.switchBusRead = function (host, action) {
    const record = OS.switchBusHosts[String(host || '')];
    if (!record) return null;
    const held = record.reads[action];
    return held === undefined ? null : held;
};

/* Whether the agent could log in the last time it tried, and when. Null when
   the bus has never said anything about this host at all. */
OS.switchBusState = function (host) {
    const record = OS.switchBusHosts[String(host || '')];
    return record && record.state ? record.state : null;
};

/* Every host the bus has spoken about, for a display that wants to say so. */
OS.switchBusHostList = function () {
    return Object.keys(OS.switchBusHosts);
};
