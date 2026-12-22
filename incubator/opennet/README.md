# OpenNet (working name)

Network monitoring and diagnostics for networks you are authorised to test. OpenNet keeps a list of targets inside an explicit scope, checks them at a conservative rate, stores an availability history and helps with latency, route, DNS, SNMP and bandwidth questions. It writes diagnostic reports as Markdown and JSON.

Incubating inside OpenSuite as registry entry D06; not released. Command line plus a desktop app (Tauri 2 + React with OpenUI). Version 0.1.0, licence Apache-2.0.

## What it does

- **Explicit scope.** Every active probe (TCP connect, ICMP echo, route trace, DNS query, SNMP request, bandwidth test) is checked against a scope list in the core before anything is sent. The default list holds the loopback, RFC 1918 and unique-local IPv6 ranges but starts **unconfirmed**: nothing is probed until the user ticks "I am authorised…" and confirms the list. Saving the list without confirming withdraws the confirmation.
  - Private, loopback, link-local, shared (100.64.0.0/10) and unique-local ranges may be added as networks.
  - Public addresses may only be added one at a time (`/32` or `/128`) and each needs its own "public address confirmed" tick. A public range is refused (`public_range`).
  - Multicast, broadcast, unspecified, `0.0.0.0/8`, `240.0.0.0/4` and `ff00::/8` are always refused, also as targets.
  - IPv4-mapped IPv6 addresses are treated as the IPv4 address. Host names are resolved first and every resolved address is compared with the scope.
  - The same check is enforced in the core, so the CLI, the desktop app and the browser bridge refuse out-of-scope targets the same way. The UI also shows the refusal (scope test, target dialog hint, inline errors).
- **Rate limits in the core.** A single limiter is shared by all probe types: probes per second (default 4, cap 10), parallel probes (default 2, cap 4), spacing per host (default 1000 ms, minimum 250 ms) and timeout (200–10000 ms). Values outside the caps are refused (`limit_range`), so limits can only be lowered. On Windows a refused TCP connection is retried by the system and is reported only after about 2 s; with a timeout of 2000 ms or less a closed port can show as `timeout` instead of `closed`. Further caps: at most 4 service ports per target, 30 hops, 20 latency samples, 2000 SNMP values per walk, 10 s per bandwidth test, monitoring interval at least 30 s, at most 64 devices per check.
- **Connection check** ("Check connection" / "Verbindung prüfen"). One button runs a fixed chain and says in plain words where the problem is: network adapter connected and has an address → router (default gateway) answers → DNS server answers → one address on the internet answers. Each step shows ok, problem or not checked, the method and how long it took. The result can be copied as text and is part of the report.
  - Router and internet: up to two ICMP echoes. Without an answer one TCP connect follows; where ICMP is not available up to two TCP connects are made instead. The ports are fixed: **80 on the router, 443 on the internet address**. A refused connection counts as an answer. These ports are used only in this check and for the two targets of the internet log, and the view names them before the first run.
  - DNS: an A query for `example.com` to the first two DNS servers of this computer that are inside the scope (one server is asked at most twice).
  - The internet step needs one public address (suggested: 9.9.9.9, Quad9, changeable). OpenNet asks once, says what is sent, when and who sees it, and adds exactly this address to the scope after an explicit tick. That works only while the scope is already confirmed. Without it the step is "not checked" and the others still run.
  - Every step goes through the scope check and the shared limiter. A router or DNS server outside the scope is "not checked". A router that ignores the check while the internet answers is not reported as a problem.
- **Internet log** ("Internet-Protokoll"). Shows from the stored checks of two monitored targets, the router and the internet address, when the connection was gone: list of outages, day timeline, totals for today, 7 and 30 days and per day, average and worst latency of the internet address. "Start recording" creates the two targets (every 60 s, or reuses existing ones with the same address and their history) and switches monitoring on; it needs the confirmed internet address. Export as two new CSV files (outages and daily totals, German files with `;`) and as a section of the report.
  - **Outage:** at least two failed checks of the internet address in a row. It starts at the first failed check and ends at the next successful one, so the times are as exact as the interval, and outages shorter than about two intervals can go unnoticed. A single missed check is counted but is not an outage. A refused TCP connect counts as an answer.
  - **Router away / internet away:** "Router away" if the router check closest in time is also part of at least two failed ones in a row, otherwise "Internet away". The cause of "Router away" can also be the cable, Wi-Fi or this computer. If the internet address answers, a silent router is not an outage.
  - **Not measured:** more than 1.5 × interval + 30 s between two checks (OpenNet closed, monitoring paused, computer asleep). This time counts neither as outage nor as available, and failed checks before and after it are not joined. Shorter pauses are not noticed. An outage next to such a gap is shown as "at least".
  - Days follow the time zone of the computer when the log is opened (23 or 25 hours when the clock changes); outages are stored in UTC and do not move. On Linux and macOS a time zone change is seen after a restart of OpenNet.
- **Targets and availability history.** Targets have a name, address, up to four service ports and an optional monitoring interval. A check sends one ICMP echo if the system allows unprivileged ICMP, plus one TCP connect per listed port. Results go into a local SQLite database (kept 90 days) with the method used. Removing a target deletes its checks; its number is never used again. Databases of earlier versions are upgraded when opened, and an older OpenNet then refuses them. The history view shows availability, average RTT, a latency chart with an up/down strip, and every check with its probes.
- **Monitoring.** A background loop checks monitored targets when they are due, within the same limiter. It is switched on and off in the toolbar.
- **Device inventory (passive).** Devices come from the neighbour (ARP) table of the computer (`/proc/net/arp` on Linux, `GetIpNetTable2` on Windows) and from addresses you checked. The user can check listed in-scope devices (ICMP plus the ports they list). There is no address sweep.
- **Interfaces, routes and resolvers** of this computer (via `netdev`, `/proc/net/route`, `/proc/net/ipv6_route`, `/etc/resolv.conf` on Linux; `GetIpForwardTable2` on Windows; default gateway only on macOS).
- **Latency.** 1–20 samples, ICMP echo or TCP connect, with loss, min/avg/max and jitter. The view always names the method used.
- **Route trace.** Linux: unprivileged UDP probes with `IP_RECVERR`/`IPV6_RECVERR`, reading the ICMP error queue (no raw socket, no root). Windows: `IcmpSendEcho2` with increasing TTL (IPv4 only). Other systems show "unavailable" with the reason.
- **DNS.** Queries for A, AAAA, CNAME, MX, NS, PTR, SOA, TXT, SRV and CAA to a server inside the scope, over UDP with a TCP retry when the answer is truncated (`hickory-proto` for the messages). Zone transfers and ANY are refused. A system lookup through the operating system resolver is offered too. The response code is shown as the standard mnemonic (NOERROR, NXDOMAIN, …).
- **SNMP, read-only.** GET of the system group or chosen OIDs, GETBULK walks of a subtree, and the interface table, with v2c (community) or v3 authPriv (SHA-2/SHA-1/MD5 with AES/DES), using the `snmp2` crate. OpenNet never sends SET; a test scans the source for it. Credentials stay in memory for one request and are never stored or logged.
- **Bandwidth between two OpenNet endpoints.** One OpenNet runs the built-in server (bound to an address of this computer, default port 47301, six-digit access code). The other measures upload or download for 1–10 s. The client sends bulk data only after the server has answered `OK` to the `OPENNET-BW/1` greeting with the right code; it is never used against third-party servers.
- **Inferred topology.** A layered graph of this computer, its interfaces, gateways, neighbours, targets and the routers seen in the last trace of each target. It is labelled as inferred everywhere (view, report, JSON `inferred: true`).
- **Diagnostic report.** Markdown and JSON with scope, limits, ICMP and trace availability, interfaces, routes, resolvers, targets with availability for the chosen range, outages, the internet log, and the stored connection checks, latency, trace, DNS, bandwidth and SNMP runs. Files are created new (`opennet-report-<time>.md/.json`, with `-1`, `-2` … on name clashes) and never overwrite existing files.

## What it does not do

- No port scanning: only the ports the user lists for a target or device (at most 4) are connected to, plus the fixed fallback ports 80 (router) and 443 (internet address) described above. No ping sweeps of address ranges.
- No OS fingerprinting, vulnerability checks, banner grabbing, credential guessing, packet injection, raw sockets, promiscuous capture or ARP spoofing.
- No SNMP SET or any other write to devices.
- No admin or root rights. Where unprivileged ICMP is not allowed, OpenNet uses TCP connect and says so; it never fakes results.
- No speed test in the connection check or the internet log. The internet address is never contacted before it is confirmed.
- No recording while OpenNet is closed: it does not install a background service.
- No bandwidth tests against public speed-test or third-party servers.
- No cloud, account or telemetry.

## Using it

Desktop app: `npm run tauri dev` in `app/` (Vite on port 5224), or build it as below. The data folder is the app's local data folder, or `OPENNET_DATA`.

Command line (`opennet`, data in `--data` or `OPENNET_DATA`):

```
opennet scope show
opennet scope add 192.168.1.0/24 --label "Home LAN"
opennet scope add 203.0.113.10 --public --label "Our web server"
opennet scope confirm
opennet scope test 192.168.1.1
opennet targets add Router 192.168.1.1 --port 443 --monitor --interval 300
opennet check 192.168.1.1 --port 443
opennet connection
opennet connection --internet 9.9.9.9 --confirm
opennet internet-log --start
opennet internet-log --csv /path/to/folder --lang de
opennet latency 192.168.1.1 --count 5 --port 443
opennet trace 192.168.1.1
opennet dns example.org --server 192.168.1.1 --type MX
OPENNET_SNMP_COMMUNITY=… opennet snmp get 192.168.1.1
opennet bw serve --bind 192.168.1.20 --duration 600
opennet bw run 192.168.1.20 --code 123456 --mode down --secs 5
opennet history 1 --range 7d
opennet monitor --once
opennet report --dir /path/to/folder --range 7d
```

SNMP credentials can be given as options, but the environment variables `OPENNET_SNMP_COMMUNITY`, `OPENNET_SNMP_AUTH_PASSWORD` and `OPENNET_SNMP_PRIV_PASSWORD` keep them out of the process list.

Every command accepts `--json`. Run `opennet --help` for the full list.

## Build and test

All commands use the shared target folder of this checkout (`CARGO_TARGET_DIR`); without it the target folder is `incubator/opennet/target`.

```
cargo test -j 2 --workspace
cargo clippy -j 2 --workspace --all-targets -- -D warnings
cargo fmt --all --check
cd app
npm ci
npm run typecheck
npm test
npm run build
node e2e/ui.e2e.mjs                       # browser e2e through the dev bridge, SHOTS=<dir> saves screenshots
npx tauri build --debug --no-bundle
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # native GUI test, NATIVE_APP=<exe> to pick the binary
```

Test layout:

- `crates/opennet-core` unit tests (scope rules, limiter, parsers for `/proc/net/*` and `resolv.conf`, dates, local days and offsets, store and upgrade of a version 1 database, topology, connection hints, outage rule with borders, gaps, midnight, time zones and clock changes) and integration tests in `crates/opennet-core/tests/service.rs`. The integration tests use only 127.0.0.1: a local TCP listener, a fake DNS server (UDP and TCP, truncation, NXDOMAIN), a fake SNMP v2c agent written for the test (it also counts SET requests, which must stay at zero), and the built-in bandwidth server. Route traces use base port 47380. The connection check gets a made-up gateway and DNS server on loopback.
- `crates/opennet-cli/tests/cli.rs` runs the CLI binary.
- `app/src-tauri/tests/commands.rs` drives the Tauri commands through the mock runtime (not a GUI test).
- `app/src/*.test.ts` (vitest): translations complete for every UI key and every core error, reason and note code; formats; port parsing; topology layout.
- `app/e2e/ui.e2e.mjs`: Playwright + Chromium against the Vite dev server (port 5254). The dev-only bridge (`/__bridge/call`, active only when `OPENNET_BRIDGE_DATA` is set) talks to one long-running `opennet ipc-serve` process, so the limiter, monitoring and bandwidth server behave as in the app. It runs its own TCP listener and fake DNS server on 127.0.0.1 and checks resulting state after each step. The internet log is tested with checks written into the test database (`node:sqlite`, Node 22.13 or later), and the "router has no internet" result with a canned answer; the internet address there is on loopback, no public address is contacted.
- `app/e2e/native.e2e.mjs`: the built desktop app through WebDriver (`tauri-driver` on Linux, Edge WebDriver on Windows) on port 4548, using `incubator/openui/tools/webdriver.mjs`. Text is entered by setting the input value and dispatching an input event, an automation workaround for dropped characters in WebDriver typing.

## Security considerations

- Scope and limits are enforced in `opennet-core` (`scope.rs`, `limits.rs`, `service.rs`), not in the UI. A probe function cannot run without a limiter permit, and every command that probes resolves and checks its target first. Tests assert that refused requests leave the probe counter at zero.
- The bandwidth server binds only to loopback, the unspecified address or an address of this computer, needs a random six-digit code from the operating system's hasher seed (not a secret for strong authentication; it prevents accidental use, the test is limited to 10 s and one session at a time), reads at most 128 bytes before the code check, closes after 5 wrong codes (it must be started again, which gives a new code) and stops with the app.
- SNMP communities and v3 passwords are never written to the database, logs or reports; v3 passwords must have at least 8 characters.
- Unprivileged ICMP on Linux needs `net.ipv4.ping_group_range` to include the user's group; OpenNet does not change it. Route tracing on Linux uses ordinary UDP sockets.
- `netdev`, used for the interface list, finds the local address by connecting a UDP socket to 10.254.254.254 without sending data. No packet leaves the computer for that.
- The desktop app uses a strict content security policy, no remote content, and only two commands (`call`, `pick_folder`).
- The local database is plain SQLite in the user's data folder.

## Limitations and not verified

- **Real networks: not verified.** All tests and measurements here ran on 127.0.0.1 in a Linux container. Behaviour against real routers, switches, SNMP agents and DNS servers has not been tested.
- **Connection check and internet log: not verified against a real router, provider or real outage,** and not with ICMP. A failing router or internet step is tested only in the decision logic, not with real timeouts.
- **ICMP echo: not verified here.** The test container has `net.ipv4.ping_group_range = 1 0`, so unprivileged ICMP is not permitted and every test used the TCP connect path. The ICMP datagram socket code (Linux) and `IcmpSendEcho2` (Windows) are type-checked but did not run.
- **Windows and macOS: not verified at runtime.** The network modules were type-checked with `cargo check --target x86_64-pc-windows-msvc` and `--target x86_64-apple-darwin` in a scratch crate without SQLite (the bundled SQLite C code cannot be cross-compiled here). The core with the connection check and internet log was type-checked with `cargo check --target x86_64-pc-windows-gnu`; the Windows time zone code did not run. CI runs the Windows build and native test; results are not known at the time of writing.
- **SNMP v3: not verified.** Only v2c was tested against the fake agent.
- Route tracing on macOS is not implemented (shown as unavailable). IPv6 tracing on Windows is not implemented.
- IPv6 neighbours are not read on Linux (only `/proc/net/arp`).
- The topology is an inference from local tables and earlier traces, not a discovery of the network.
- DNS answers are shown as `hickory-proto` formats the record data.

## Measured numbers

All numbers come from runs on 2026-12-10 in a Linux container (kernel 6.18.44, 4 vCPU, rustc 1.97.0, Node 22.23.5, Playwright 1.63.0 Chromium, WebKitGTK through `tauri-driver`). Debug builds only; no release build was measured. These are loopback numbers. They say nothing about real networks.

| What | Command | Result |
|---|---|---|
| Rust tests | `cargo test -j 2 --locked --workspace` | core unit 21 passed (1.00 s), core integration 13 passed (4.17 s), CLI 3 passed (0.87 s), mock runtime 2 passed (0.33 s) |
| vitest | `npm test` | 10 passed (2 files) |
| Browser e2e | `node e2e/ui.e2e.mjs` | 17 passed, 0 failed |
| Native GUI (Linux, xvfb, WebKitGTK) | `xvfb-run … node e2e/native.e2e.mjs` | 8 passed, 0 failed |
| Rate limit, defaults (4/s, 2 parallel, 1000 ms per host) | `opennet latency 127.0.0.1 --count 5 --port 47320` | wall time 4.04 s for 5 probes; RTT min/avg/max 0.078/0.085/0.103 ms over TCP connect |
| Rate limit, at the caps (10/s, 4 parallel, 250 ms per host) | same after `opennet limits --rate 10 --concurrency 4 --host-interval-ms 250` | wall time 1.01 s for 5 probes; RTT avg 0.082 ms |
| Raising a limit above the cap | `opennet limits --rate 11` | refused: `rate must be between 1 and 10 [limit_range]`, exit 1 |
| Latency in the native app | native e2e, 3 probes, TCP connect | 0.06 / 0.08 / 0.11 ms, 0 % loss |
| Loopback bandwidth, debug build, 1 s | native e2e (built-in server and client) | 11305.352 Mbit/s |
| Loopback bandwidth, debug CLI through the dev bridge, 1 s | browser e2e | about 15571 Mbit/s (varies by run) |
| Desktop binary size (debug, unstripped) | `npx tauri build --debug --no-bundle` | 49,362,048 bytes |
| Frontend bundle | `npm run build` | JS 356,402 bytes, CSS 31,189 bytes (uncompressed) |

Loopback bandwidth mostly measures memory copies in this container, not a network link.

## Dependencies

| Component | Version | Licence |
|---|---|---|
| rusqlite (bundled SQLite, public domain) | 0.43.0 | MIT |
| hickory-proto | 0.26.4 | MIT OR Apache-2.0 |
| snmp2 (features `crypto-rust`, `heap_buffers`) | 0.5.3 | MIT OR Apache-2.0 |
| netdev | 0.48.1 | MIT |
| socket2 | 0.6.5 | MIT OR Apache-2.0 |
| ipnet | 2.12.3 | MIT OR Apache-2.0 |
| libc | 0.2.191 | MIT OR Apache-2.0 |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 |
| serde, serde_json | 1.0.230, 1.0.157 | MIT OR Apache-2.0 |
| clap, anyhow, tempfile (tests) | 4.6.10, 1.0.105, 3.27.0 | MIT OR Apache-2.0 |
| tauri, tauri-build, tauri-plugin-dialog | 2.13.0, 2.8.0, 2.9.0 | Apache-2.0 OR MIT |
| React, React DOM | 19.3.1 | MIT |
| @tauri-apps/api | 2.13.0 | Apache-2.0 OR MIT |
| Vite, Vitest | 8.4.2, 5.1.2 | MIT |
| TypeScript | 5.9.3 | Apache-2.0 |
| Playwright (tests) | 1.63.0 | Apache-2.0 |
| OpenUI (this repository) | – | Apache-2.0 |

## Screenshots

Browser screenshots (Chromium through the dev bridge, synthetic loopback data) in `docs/screenshots/`: `opennet-light-1280.png`, `opennet-dark-1280.png`, `opennet-dark-1920.png`, `opennet-dark-2560.png`, `opennet-dark-3440.png`, `opennet-dark-3840.png`, `opennet-de-light-1280.png` and one light screenshot per view; `opennet-connection-de-dark-1280.png` and `opennet-internet-log-de-dark-1280.png` for the connection check and the internet log. Native screenshots are named `opennet-native-*`.
