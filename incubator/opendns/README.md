# OpenDNS (working name, must be renamed)

> **Name warning.** "OpenDNS" is a registered trademark of Cisco Systems, Inc. This project has no connection to Cisco or its OpenDNS service. The name is only a working name inside the incubator; folder, crate and binary names keep it until the owner picks a new one. **The name must be changed before any public release.**

A self-hosted DNS resolver with a network-wide filter for advertising, tracking and malware domains. It answers DNS queries from the devices you allow, forwards everything else to encrypted upstream servers (DNS-over-TLS or DNS-over-HTTPS), caches the answers and blocks domains from filter lists you choose.

Incubating inside OpenSuite; not released. Headless service (`opendns serve`), command line, and a desktop app (Tauri 2 + React) that runs the service itself or manages a running `opendns serve`.

## What it does

- **Resolution and cache.** UDP and TCP on one listen address. Answers are cached in an LRU cache (default 10,000 entries) using the answer TTL, clamped to the configured minimum and maximum. "Not found" answers (NXDOMAIN and empty answers) are cached for the SOA minimum, capped by a separate maximum. SERVFAIL and truncated answers are never cached.
- **Encrypted upstreams.** DNS-over-TLS (RFC 7858, port 853) and DNS-over-HTTPS (RFC 8484, POST `application/dns-message`, HTTP/2 or HTTP/1.1). Certificates are always checked: rustls with the system certificate store (rustls-native-certs), or the built-in Mozilla list (webpki-roots) when the system store cannot be read. There is no option to turn checking off. Plain DNS over UDP/TCP can be configured but is marked as unencrypted in the app. Upstreams are tried in order; one that failed three times in a row moves to the end for 30 seconds. A DoH upstream can have a bootstrap IP, so its host name does not need to be resolved first.
- **Default upstreams.** A new configuration uses Quad9 over DoT (9.9.9.9, `dns.quad9.net`) and Quad9 over DoH. That means queries that are not answered locally go to Quad9 until you change it. Other known servers (Cloudflare, Mullvad, Digitale Gesellschaft) are offered as presets only.
- **Filter lists (advertising, tracking, malware, other).** Lists are downloaded only from `https://` addresses you enter, or read from a local file. OpenDNS ships **no** list. Well-known public lists are shown as suggestions with their licence; none is active until you add it. Formats: hosts files (`0.0.0.0 domain`), one domain per line, `*.domain` (subdomains only), AdBlock-style `||domain^` (with `$important`, `$all`, `$document`) and `@@||domain^` exceptions. Cosmetic rules, path rules and rules with other options are counted as unsupported and skipped.
- **Allowlists.** Own allow rules, allow-type lists and `@@` exceptions of a list. Order of decisions: own allow rules, allow lists, own block rules, block lists of the categories the client's group blocks. Allowed beats blocked, also when a CNAME target of the allowed name is blocked. `example.com` includes its subdomains, `*.example.com` means only the subdomains.
- **Tracking protection.** Besides tracking lists, CNAME targets are checked: an answer whose CNAME chain leads to a blocked domain is blocked too (catches CNAME-cloaked first-party trackers). Can be turned off.
- **Blocked answer.** `0.0.0.0` / `::` (default), NXDOMAIN or REFUSED, with a configurable TTL.
- **Pause filtering.** For 5 minutes, 30 minutes, 1 hour or until tomorrow (the next local midnight), for all devices or one client group, from the toolbar or `opendns pause`. A banner shows the countdown and "Resume now". A pause always ends by itself; there is no unlimited one (use the filter switch of the group for that). See "Pause" below.
- **Why is this blocked?** Type a domain in the toolbar (Ctrl+K), or click an entry in the query log or under "Recently blocked". The app shows each check in order: own rules, each list with its name and matching rule, exceptions, categories that are off for the group, and CNAME targets. The steps are reported by the same function that answers queries. The check sends nothing upstream; "Ask the service" sends a real query, which may be forwarded. "Allow this domain" and "Block this domain" first show the result before and after and the listed subdomains that are affected; the new rule can be undone.
- **Local records.** A, AAAA and CNAME records for names in your network (for example `nas.home.arpa`). A and AAAA records also answer reverse (PTR) queries. Local records are never filtered and never forwarded.
- **Per-device policies.** Client groups by IP address or CIDR range. Each group has filtering on or off and its own set of blocked categories. The first group whose range contains the client applies; all other allowed clients use the default group.
- **Query statistics.** Hourly totals in SQLite: queries, blocked, from cache, by result, group, blocked category, top domains, top blocked domains, upstream server, and by client only while the query log is on (same anonymisation).
- **Privacy-preserving log.** Query log mode `off`, `anonymised` (default: IPv4 shortened to /24, IPv6 to /48, both configurable) or `full`. Entries are deleted after the retention period (default 7 days) and above a maximum number of rows (default 200,000); statistics have their own retention (default 90 days). Nothing is sent anywhere.
- **Automatic filter updates.** Every list is checked on a schedule (default every 24 hours; off switch in Settings). Downloads: HTTPS only, redirects only to HTTPS (at most 5), size limit (default 32 MiB), `ETag` / `If-None-Match` and `Last-Modified` / `If-Modified-Since`, format check (HTML pages and files with more unreadable than readable lines are refused). If a download fails or the content is not a usable list, the previous version stays in use and the error is shown next to the list.
- **Administration.** Desktop app with overview, query log, statistics charts, filter lists, own rules, client groups, local records, upstream servers and settings; command line for every setting (`opendns --help`).

## What it does not do

- It is not a recursive resolver: it always forwards to upstream servers. No DNSSEC validation (DNSSEC records from upstream are passed through to clients that ask for them). No DNS-over-QUIC, no DNS-over-TLS or DNS-over-HTTPS *server* for clients; clients talk plain DNS to OpenDNS on your network.
- No DHCP server, no automatic device names from DHCP, no blocking by MAC address.
- No cosmetic or URL-path filtering (that needs a browser extension).
- It never opens firewall ports, never changes system DNS settings and never asks for administrator rights.
- It never executes anything it downloads.

## Pause

- The end time is stored in `pause.json`, so a restart neither loses nor extends a pause. A running `opendns serve` applies a pause or "Resume now" within 2 seconds, the desktop app's own service at once. The end is checked for every query.
- Local records, allowed client ranges, the open-resolver rules, rate limits, the query log and statistics work as usual during a pause.
- Clock changes: the running service also measures the elapsed time, so setting the clock back does not make a pause longer. Setting it forward past the end, or starting the service with a clock before the start of the pause, ends it. If the clock is set back while the service is stopped, a pause can last longer than planned, but never longer than its full length from the next start.
- A damaged, too large or newer `pause.json`, or one with a length above 26 hours, means no pause. It is replaced when a new pause starts.
- **What the server caches:** only upstream answers, never "blocked" answers. Every query is decided again, so a pause and its end apply to cached answers too.
- **What clients cache themselves:** after a pause starts, a device can keep a "blocked" answer for the blocked TTL (default 60 s). After it ends, a device can keep an unblocked answer until its TTL runs out (up to the configured maximum TTL, default one day). OpenDNS cannot clear these caches; reopening the browser or clearing the DNS cache of the device helps.

## Exposure protection (no accidental open resolver)

An open resolver on the internet is abused for amplification attacks. These rules are enforced at startup and on every configuration change (the running service keeps its previous configuration if a change breaks a rule):

- Default listen address is `127.0.0.1`, port 5335; default allowed clients are `127.0.0.0/8` and `::1/128`.
- Every query from a client outside the allowed client ranges gets `REFUSED` (tested from `127.0.0.2` against a service that allows only `127.0.0.1/32`, and at engine level from a public source address).
- Client ranges wider than `/8` (IPv4) or `/16` (IPv6), for example `0.0.0.0/0`, are always refused (`open_resolver`).
- Listening on a non-loopback address needs at least one allowed range that is not loopback.
- Listening on a wildcard (`0.0.0.0`, `::`) or a public address, or allowing a public client range, needs an explicit confirmation: the "I confirm…" setting or `opendns serve --confirm-public-exposure`. Without it, startup fails with `public_bind` / `public_clients`.
- Per-client rate limit (token bucket, default 50 queries per second, burst 300); excess queries are dropped. Limits the table size to 65,536 clients.
- UDP answers larger than the client's EDNS size (capped at 1232 bytes by default) or 512 bytes without EDNS are truncated with the TC bit so the client retries over TCP. `ANY` queries get a minimal HINFO answer (RFC 8482) or NOTIMP. Zone transfers (AXFR/IXFR), other classes than IN and other opcodes are refused; malformed packets get FORMERR or are dropped.
- Another OpenDNS process on this computer (command line, app) can ask the running service which CNAME targets of one domain are in the cache. This uses the existing DNS port, no new one. It needs the random key in `service.key` (new at each start, readable only by the user on Linux and macOS), an allowed client range and an address of this computer. Everyone else gets `REFUSED` as before. These requests are not counted or logged.
- TCP: at most 128 connections at once (configurable), 10 s idle timeout, at most 100 queries per connection.

### Using it for your network (port 53)

Devices expect DNS on port 53, which is a privileged port. OpenDNS itself never asks for administrator rights; you grant them once yourself. **Not verified** on real networks and real devices.

1. In Settings (or `opendns listen 192.168.1.2 53` and `opendns clients 192.168.1.0/24`), set the listen address to this computer's LAN address and allow your LAN range.
2. Linux: allow the binary to bind low ports, `sudo setcap 'cap_net_bind_service=+ep' /path/to/opendns` (repeat after each update), or lower the unprivileged port start for the whole system, `sudo sysctl net.ipv4.ip_unprivileged_port_start=53`. Alternatively keep port 5335 and redirect with your firewall (for example `nft` / `iptables` `REDIRECT` from 53 to 5335). On systems with `systemd-resolved`, port 53 on `127.0.0.53` is taken; listen on the LAN address instead.
3. Windows: binding port 53 does not need administrator rights, but the Windows Firewall must allow inbound UDP and TCP 53 for the program. Not verified.
4. Point your router's DHCP DNS setting (or each device) at this computer.

Run it as a service with `opendns serve`; it stops cleanly on Ctrl+C or SIGTERM.

## Data

Data folder: `%LOCALAPPDATA%\org.openecosystem.opendns` on Windows, `~/.local/share/org.openecosystem.opendns` on Linux (`$XDG_DATA_HOME` respected); `--data` or `OPENDNS_DATA` override it. The desktop app and `opendns serve` use the same folder, so the app shows a running `opendns serve` and edits its configuration.

- `config.json` (`"format": "opendns-config", "version": 1`), written atomically. A `revision` number protects against lost updates: a change based on an old revision is refused with `config_changed`. A damaged or newer file is never overwritten.
- `lists/<id>.txt`: last good copy of each list; `lists/generation` tells a running service to reload.
- `opendns.db` (SQLite, WAL): query log, hourly statistics, list update state (ETag, Last-Modified, counts, last error).
- `pause.json`: start and end of each running pause (`pause.lock` protects it); removed when no pause is left.
- `service.key`: key for reading CNAME targets from the running service; removed on a clean stop.
- `status.json`: heartbeat of the running service every 2 s (counters, cache, upstream health). A service counts as running while it is less than 15 s old. Removed on a clean stop.

The running service checks `config.json` and `lists/generation` every 2 seconds and applies changes without restart, except the listen address and port (shown as "restart required").

## Command line

```
opendns serve [--listen 127.0.0.1:5335] [--confirm-public-exposure]
opendns status [--json] | check | config | explain <domain> [--client <ip> | --group <id>] | query <domain> [--type A]
opendns pause 5m|30m|1h|tomorrow [--group <id>] | resume [--group <id>]
opendns listen <address> <port> [--no-tcp] | clients <range>...
opendns upstream-add <id> --kind tls|https|udp|tcp [--address …] [--server-name …] [--url …] [--bootstrap …] | upstream-remove <id>
opendns list-add <id> --name … (--url https://… | --file <path>) [--category ads|tracking|malware|other] [--allowlist] | list-remove <id> | lists | update [<id>]
opendns block <domain> | allow <domain> | unrule <domain>
opendns record-add <name> a|aaaa|cname <value> [--ttl 300] | record-remove <name>
opendns group-add <id> --name … --client <range>... [--category …]... [--no-blocking] | group-remove <id>
opendns log [--limit 50] [--outcome blocked] [--search …] | stats [--hours 24] [--json] | clear-log [--stats]
```

`opendns update` exits with code 2 if a list could not be updated.

## Verification

The results below are from a cloud VM: the test suites from 2026-12-22, the native GUI test and the benchmark from 2026-12-10 (Linux 6.18, 4 vCPU, rustc 1.97.0, Node 22.23, Playwright 1.63.0 with Chromium, WebKitGTK through tauri-driver 2 under Xvfb). All network tests run on 127.0.0.1 only, with fake upstream servers inside the tests; nothing contacts a real DNS server or list publisher. TLS tests use a test CA generated per test with rcgen and trusted only by that test. Test data is synthetic and in temporary folders.

| Suite | Command | Result |
|---|---|---|
| Core unit tests (domains, rule parsing, configuration validation, exposure rules, cache TTL, filters, log/statistics; pause: time borders, restart, clock changes, midnight across daylight saving, damaged files) | `cargo test -p opendns-core --lib` | 35 passed |
| Server over loopback UDP/TCP: refused clients (from 127.0.0.2 and a public source address), public bind needs the flag, block modes, local records/CNAME/PTR, groups, CNAME cloaking, truncation and TCP retry, ANY, negative caching, rate limit, SERVFAIL, log modes, malformed packets, pause per group with cached answers, limits during a pause, allow rule against a blocked CNAME target, key for cached CNAME targets | `cargo test -p opendns-core --test server` | 18 passed |
| DoT and DoH upstreams against local TLS servers: trusted test CA, untrusted certificate, wrong name, DoH with bootstrap, fallback | `cargo test -p opendns-core --test tls` | 5 passed |
| List updates from a local HTTPS server: ETag/304, HTML refused and last good list kept, size limit, HTTP status, redirect to http refused, untrusted certificate, file source, running service picks up an update | `cargo test -p opendns-core --test updates` | 4 passed |
| Service commands (dispatcher used by CLI and app; steps of a decision, rule preview and undo, pause, recently blocked with the log off) | `cargo test -p opendns-core --test service` | 7 passed |
| CLI (help, refusal of public bind, configuration commands, headless `serve` answering and following configuration changes, pause over a restart, wildcard rules) | `cargo test -p opendns-cli` | 6 passed |
| Tauri commands with the Tauri mock runtime (not a GUI test) | `cargo test -p opendns-app` | 2 passed |
| Frontend unit tests (translations complete in both languages, every core error code and field translated, de-CH/en-GB formats, countdown) | `npm test` (vitest) | 12 passed |
| Browser end-to-end (Vite + Chromium, real `opendns serve` on 127.0.0.1:47431, real CLI through the dev bridge, real DNS queries from Node) | `node e2e/ui.e2e.mjs` | 16 passed, 0 failed |
| Native GUI (built debug app, WebKitGTK, Xvfb; service started in the app on 127.0.0.1:47432, queries, blocking from the log, stop closes the port) | `xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs` | 4 passed, 0 failed |
| Lint | `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, `npm run typecheck` | clean |

`cargo test --locked --workspace` runs all Rust tests above, `concurrent_open` (1) included: 78 in total. The browser test checks real state after each UI action: the DNS answer of the running service changes after blocking from the log, removing the rule, adding a local record and adding an unfiltered client group; pausing and resuming, allowing a domain after the preview and undoing it; the check sends nothing to the upstream; refused settings (open resolver, public bind, http list) leave `config.json` unchanged; with the log off no new query is logged.

### Measured

Benchmark: `cargo build --release -p opendns-core --example bench`, then `target/release/examples/bench` (query log anonymised, the default) and `target/release/examples/bench --log off`. The bench starts the real server on 127.0.0.1 with a local fake upstream, rate limit off, one block rule. Latency: 20,000 sequential queries from one UDP socket after 200 warm-up queries. Throughput: closed loop, each client thread has one query outstanding, 5 seconds. Same VM as above, shared with other build jobs (load average 4.35 when the run started), so the numbers are noisy; client threads and the server share the 4 vCPUs. Raw output: `docs/benchmark-raw.txt`.

| Query | Log | Latency p50 / p99 | Throughput 1 / 4 / 16 clients |
|---|---|---|---|
| Cache hit | anonymised | 55.8 µs / 139.1 µs | 18,278 / 47,299 / 51,500 q/s |
| Blocked | anonymised | 20.9 µs / 104.5 µs | 27,830 / 48,428 / 57,244 q/s |
| Cache hit | off | 14.3 µs / 56.6 µs | 22,119 / 44,528 / 64,714 q/s |
| Blocked | off | 55.2 µs / 129.8 µs | 15,993 / 47,735 / 54,683 q/s |

The two runs disagree by a factor of up to 2.6 for the same kind of query, which shows how much the load of the shared VM changed during the run; they show the order of magnitude (tens of microseconds on loopback, about 45,000 to 65,000 queries per second with 4 or more clients), not a difference between log modes. No measurement on dedicated hardware or with real clients was done.

## Not verified

- No run on a real network, with real devices, a real router or on port 53.
- No contact with real upstream servers: Quad9, Cloudflare, Mullvad and Digitale Gesellschaft addresses and TLS names in the defaults and presets were written from public documentation and not tested here. The same applies to the suggested list URLs and their licences (StevenBlack hosts MIT; AdGuard DNS filter GPL-3.0; HaGeZi GPL-3.0; EasyPrivacy GPL-3.0-or-later / CC BY-SA 3.0; URLhaus CC0-1.0). Check each list's current licence before use.
- Real public filter lists were not downloaded; parsing was tested with synthetic lists only.
- No run on Windows or macOS. A Windows cross-check (`cargo check --target x86_64-pc-windows-msvc`) could not run in this VM because `ring` and SQLite need the Windows C headers. The CI workflow runs the tests and the native test on Windows.
- Accessibility was not checked with a screen reader.

## Limitations and notes

- rustls uses the `ring` crypto provider; it offers no post-quantum key exchange.
- The DoH client ignores `HTTP_PROXY`/`HTTPS_PROXY`, because a DNS resolver must not depend on proxy settings that may themselves need DNS. List downloads do use the system proxy settings.
- Group matching uses the source address; behind NAT or a second router all devices look like one client.
- Clients that use their own DoH (many browsers) or hard-coded DNS servers bypass any DNS filter.
- Blocking by domain cannot block ads served from the same domain as the content.
- "Recently blocked" comes from the query log. With the log off it shows nothing, also not older entries.
- CNAME targets in "Why is this blocked?" are only known while the domain is in the cache of the running service.
- Statistics are hourly; the query log list shows the newest 500 matching entries.
- The listen address and port need a stop and start of the service.

## Layout

- `crates/opendns-core`: configuration, exposure rules, list parser and filters, cache, upstream clients (UDP, TCP, DoT, DoH), DNS engine, server, list updater, SQLite log and statistics, and the command dispatcher used by the CLI and the app. `examples/bench.rs`: the benchmark.
- `crates/opendns-cli`: `opendns` command line, including the hidden `ipc` command used by the browser test bridge.
- `app/`: React UI (`src/`), Tauri shell (`src-tauri/`), browser and native tests (`e2e/`).

## Build and test

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cd app && npm ci && npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs                       # needs target/debug/opendns (or OPENDNS_BIN); SHOTS=<dir> saves screenshots
npx tauri build --debug --no-bundle
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # NATIVE_APP=<binary> optional
npm run tauri dev                          # desktop app, Vite port 5225
```

`CARGO_TARGET_DIR` is respected by both e2e scripts. The browser test starts Vite on port 5255 with a dev-only bridge (`/__bridge/call`, active only when `OPENDNS_BRIDGE_DATA` is set) that runs `opendns ipc` for every call, and runs `opendns serve` on 127.0.0.1:47431 (`OPENDNS_E2E_PORT`). The native test drives the app through WebDriver on port 4550 (native driver on 4551) and lets the app serve on 127.0.0.1:47432 (`OPENDNS_NATIVE_PORT`).

## Screenshots

`docs/screenshots/`, all with synthetic domains, a local fake upstream and temporary folders. Browser screenshots (Chromium, from `SHOTS=<dir> node e2e/ui.e2e.mjs`): `opendns-overview-light-1280.png`, `opendns-log-light-1280.png`, `opendns-lists-light-1280.png`, `opendns-presets-light-1280.png`, `opendns-settings-light-1280.png`, `opendns-de-light-1280.png` (German, Swiss formats), `opendns-overview-dark-1280.png`, `opendns-why-paused-de-dark-1280.png` (German: pause, undo and "Warum blockiert?"), `opendns-rule-de-dark-1280.png` (German: rule preview), `opendns-dark-{1280,1920,2560,3440,3840}.png`. Native app screenshots from the native test on Linux: `opendns-native-linux-webdriver.png` and `opendns-native-linux-xvfb.png`.

## Dependencies

Rust: hickory-proto 0.26 (MIT OR Apache-2.0, DNS message encoding only), rustls 0.23 (Apache-2.0 OR ISC OR MIT) with ring 0.17 (Apache-2.0 AND ISC), tokio 1 (MIT), tokio-rustls 0.26 (MIT OR Apache-2.0), rustls-native-certs 0.8 (Apache-2.0 OR ISC OR MIT), webpki-roots 1 (CDLA-Permissive-2.0), reqwest 0.13 (MIT OR Apache-2.0), rusqlite 0.43 with bundled SQLite (MIT; SQLite is public domain), ipnet 2 (MIT OR Apache-2.0), lru 0.18 (MIT), serde / serde_json / clap / anyhow (MIT OR Apache-2.0), tauri 2 and tauri-plugin-dialog 2 (Apache-2.0 OR MIT). Tests only: rcgen 0.14 (MIT OR Apache-2.0), tempfile 3 (MIT OR Apache-2.0).

JavaScript: React 19 (MIT), @tauri-apps/api 2 (Apache-2.0 OR MIT), OpenUI (this repository). Development only: Vite 8 (MIT), @vitejs/plugin-react (MIT), Vitest 5 (MIT), TypeScript 5 (Apache-2.0), Playwright 1.63 (Apache-2.0), @tauri-apps/cli 2 (Apache-2.0 OR MIT).

No third-party filter list is included.

## Licence

Apache-2.0, see `LICENSE`. (The ecosystem registry proposes AGPL-3.0 for this project; that is not decided.)
