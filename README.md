# LogSlash

### The Pre-Ingestion Log Firewall

![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)
![Rust](https://img.shields.io/badge/rust-1.70%2B-orange.svg)
![Build](https://img.shields.io/badge/build-passing-brightgreen.svg)

> Reduce log ingestion volume by 60–90% before logs reach Datadog, Splunk, or Loki.
> Preserve critical signals. Eliminate duplicate noise. Cut observability costs.

---

## The Problem

Every production stack generates logs. Most of that volume is noise.

A typical microservices deployment produces **1–5 GB of logs per hour**. The majority are structurally identical — health checks, retry loops, connection timeouts, cache misses — the same patterns repeating with different timestamps, IPs, and request IDs.

Observability bills often grow faster than infrastructure costs. It's not unusual for teams to discover:

- Logging costs exceeding compute costs
- 70–90% of ingested logs are structural duplicates
- Critical signals buried under retry and health-check spam
- Engineers afraid to add logging because of cost implications

The industry calls this the **Observability Tax** — and most teams accept it because the alternative (manually tuning log levels across hundreds of services) doesn't scale.

## The Solution

**LogSlash** is a lightweight filtering proxy that sits *before* your observability pipeline. It inspects each log line in real-time, fingerprints its structural pattern, and suppresses high-frequency duplicates — forwarding only unique signals and periodic summaries.

```
┌──────────────┐                    ┌─────────────────────────┐                  ┌──────────────────┐
│  Log Sources │   POST /logs       │       LogSlash          │   filtered       │ Datadog / Splunk │
│  (apps, k8s, │ ──────────────────→│                         │ ───────────────→ │ Loki / Elastic   │
│   sidecars)  │                    │  normalize → hash →     │                  │                  │
└──────────────┘                    │  dedup → forward        │                  └──────────────────┘
                                    └─────────────────────────┘
                                           │
                                           ▼
                                    "Connection timeout" × 847 → suppressed
                                    1 summary log emitted with count metadata
```

LogSlash **does not replace** your observability platform. It reduces the volume of data sent to it — so the logs that arrive are the ones that matter.

Your applications don't change. Your observability platform doesn't change. LogSlash drops in between and removes the noise.

---

## When LogSlash Makes Sense

LogSlash is a good fit if:

- Your monthly observability bill has a significant per-GB ingestion component
- You see the same log patterns repeated hundreds or thousands of times per minute
- You run retry-heavy microservices, health-checked infrastructure, or chatty sidecars
- You want cost reduction without touching application code or log levels

LogSlash is **not** a replacement for structured logging, log sampling at the SDK level, or observability platform features like exclusion filters. It's a complementary layer that operates at the infrastructure level.

---

## How It Works

1. **Ingest** — Logs arrive via `POST /logs` (JSON array or plaintext, one line per entry)
2. **Normalize** — Timestamps, IPs, UUIDs, and numbers are stripped to extract the structural skeleton
3. **Fingerprint** — The normalized pattern is hashed with FNV-1a (64-bit)
4. **Deduplicate** — A sliding time window tracks how many times each fingerprint has appeared
5. **Decide** —
   - First occurrence → **pass through**
   - Below threshold → **pass through**
   - Above threshold → **drop**, increment counter
   - `ERROR` or `WARN` → **always pass** (never suppressed)
6. **Summarize** — When a window expires, a summary log is emitted: `"pattern X repeated N times"`
7. **Output** — Filtered logs go to stdout (default) or any HTTP endpoint

---

## Will I Lose Important Logs?

This is the right question to ask about any log filtering system. Here's how LogSlash handles it:

- **ERROR and WARN logs are never dropped.** Regardless of frequency, every error and warning passes through unconditionally.
- **First occurrence always passes.** Even for noisy patterns, the first instance within each time window is forwarded so you always see the pattern at least once.
- **Summaries preserve counts.** When duplicates are suppressed, LogSlash emits a summary with the exact count, first-seen and last-seen timestamps — so you know *that* it happened and *how often*.
- **Thresholds are tunable.** You control the suppression threshold (`--threshold`) and window size (`--window`). Start conservative and tighten as you gain confidence.

What you lose: the 500th identical `Connection timeout to db-replica-3 after 250ms` log within a 60-second window. What you keep: the first few, plus a summary that says it happened 500 times.

---

## Safety Principles

1. **Errors are sacred.** `ERROR` and `WARN` logs are never filtered, never aggregated, never touched.
2. **No silent drops.** Every suppressed pattern produces a summary log with metadata (count, timestamps, fingerprint).
3. **Transparent behavior.** The `/health` endpoint reports active bucket count. Response payloads include `received`, `passed`, and `dropped` counts for every batch.
4. **Conservative defaults.** The default threshold of 100 per 60-second window means suppression only kicks in for genuinely high-frequency patterns.

---

## Key Features

| Feature | Detail |
|---------|--------|
| **HTTP Ingest** | `POST /logs` — accepts JSON arrays and plaintext |
| **Pattern Fingerprinting** | Normalizes away volatile tokens (IPs, UUIDs, timestamps, numbers), then hashes |
| **Sliding-Window Dedup** | Configurable window (default 60s) and threshold (default 100) |
| **Critical Log Bypass** | `ERROR` and `WARN` logs are never dropped, regardless of frequency |
| **Summary Emission** | Expired windows emit `[LogSlash Summary]` with count, first/last seen |
| **Flexible Output** | stdout (default) or forward to any HTTP endpoint via `--output-url` |
| **Lock-Free Concurrency** | DashMap-backed engine — no mutex contention under load |
| **Tiny Footprint** | ~5 MB binary, minimal memory, async I/O via Tokio |

---

## Architecture

```
src/
├── main.rs           Entry point — CLI parsing, tracing, server bootstrap
├── config.rs         AppConfig struct via clap (--threshold, --window, --port, --output-url)
├── server.rs         Axum HTTP handlers: POST /logs, GET /health, GET /metrics
├── fingerprint.rs    Normalize log text → FNV-1a 64-bit hash
├── dedup.rs          DashMap-backed sliding-window deduplication engine
├── metrics.rs        AtomicU64 counters + Prometheus text exposition
├── output.rs         OutputSink trait → StdoutSink / HttpSink
└── types.rs          Shared types: LogEntry, FilteredLog, LogLevel, AggregatedMeta

tools/
└── generate_logs.py  Dummy log traffic generator for testing
```

**Data flow through the pipeline:**

```
POST /logs → parse (JSON/plaintext)
           → normalize (strip volatile tokens)
           → fingerprint (FNV-1a hash)
           → dedup engine (check sliding window)
               ├── Pass → OutputSink (stdout or HTTP)
               └── Drop → increment counter (summary emitted on flush)
```

---

## Quick Start

### Prerequisites

- [Rust 1.70+](https://rustup.rs/)
- Visual Studio Build Tools with C++ workload (Windows) — see [Windows Build Guide](#windows-build-guide)
- Python 3.6+ (optional, for the log generator)
- Docker (optional)

### Build

```bash
cargo build --release
```

### Run

```bash
# Defaults: threshold=100, window=60s, port=3100, output=stdout
cargo run --release

# Custom settings
cargo run --release -- --threshold 20 --window 30 --port 8080

# Forward to a downstream endpoint
cargo run --release -- --output-url http://localhost:9200/_bulk
```

### Docker

```bash
# Build
docker build -t logslash .

# Run
docker run -p 3100:3100 logslash

# Run with custom flags
docker run -p 3100:3100 logslash --threshold 20 --window 30
```

---

## CLI Flags

| Flag | Default | Description |
|------|---------|-------------|
| `--threshold` | `100` | Max duplicate count per fingerprint per window before suppression |
| `--window` | `60` | Sliding window duration in seconds |
| `--port` | `3100` | HTTP listen port |
| `--output-url` | *(stdout)* | Optional HTTP endpoint to forward filtered logs |

---

## Example Requests

### JSON Array

```bash
curl -X POST http://localhost:3100/logs \
  -H "Content-Type: application/json" \
  -d '[
    {"message": "Connection timeout to db-replica-3 after 250ms", "level": "INFO"},
    {"message": "ERROR Disk usage at 95% on /var/log", "level": "ERROR"},
    {"message": "Connection timeout to db-replica-7 after 180ms", "level": "INFO"},
    {"message": "Cache miss for key user:42:session", "level": "DEBUG"}
  ]'
```

**Response:**
```json
{"received": 4, "passed": 4, "dropped": 0}
```

### Plaintext (one log per line)

```bash
curl -X POST http://localhost:3100/logs \
  -H "Content-Type: text/plain" \
  -d 'INFO Connection timeout to db-replica-3 after 100ms
ERROR Disk full on /var/log
INFO Connection timeout to db-replica-5 after 340ms
WARN Memory usage above 80% on node-7'
```

### Health Check

```bash
curl http://localhost:3100/health
```

```json
{"status": "ok", "service": "logslash", "active_buckets": 12}
```

### Prometheus Metrics

```bash
curl http://localhost:3100/metrics
```

```
# HELP logslash_received_total Total number of log lines received.
# TYPE logslash_received_total counter
logslash_received_total 10847

# HELP logslash_passed_total Total number of log lines forwarded.
# TYPE logslash_passed_total counter
logslash_passed_total 2103

# HELP logslash_dropped_total Total number of log lines suppressed.
# TYPE logslash_dropped_total counter
logslash_dropped_total 8744

# HELP logslash_reduction_ratio Ratio of dropped to received logs (0.0–1.0).
# TYPE logslash_reduction_ratio gauge
logslash_reduction_ratio 0.8061

# HELP logslash_active_buckets Number of active fingerprint buckets.
# TYPE logslash_active_buckets gauge
logslash_active_buckets 23
```

---

## Load Testing

Use the included Python log generator to simulate realistic traffic:

```bash
python tools/generate_logs.py --count 1000 --batch-size 50
```

The generator sends a weighted mix of log types:
- **80%** noisy INFO patterns (connection timeouts, cache misses, retries)
- **10%** WARN (memory, rate limits)
- **5%** ERROR (disk full, OOM, TLS failures)
- **5%** rare patterns (deployments, schema migrations)

### Options

```bash
python tools/generate_logs.py \
  --url http://localhost:3100/logs \
  --count 10000 \
  --batch-size 100 \
  --delay 0.05
```

---

## Demo Scenario

Start LogSlash with an aggressive threshold to see dedup in action:

```bash
# Terminal 1 — Start LogSlash
cargo run --release -- --threshold 5 --window 30

# Terminal 2 — Fire 10,000 logs
python tools/generate_logs.py --count 10000 --batch-size 100
```

**Typical output:**

```
==================================================
  RESULTS
==================================================
  Total received : 10000
  Total passed   :  ~2000
  Total dropped  :  ~8000
  Reduction      :  ~80%
  Throughput     :  ~5000 logs/sec
==================================================
```

### What this means at scale

| Metric | Before LogSlash | After LogSlash (est.) |
|--------|-----------------|----------------------|
| Hourly ingest | 1 GB | ~200 MB |
| Daily ingest | 24 GB | ~5 GB |
| Monthly platform cost | $4,800 | ~$960 |

> Actual reduction depends on your log mix. Workloads with high duplication (retry loops, health checks) will see the most benefit.

---

## Deployment Options (MVP)

| Option | Setup | Best For |
|--------|-------|----------|
| **Sidecar** | Run alongside your app, forward logs through LogSlash | Single-service testing |
| **Gateway** | Run as a central proxy, point all log shippers at it | Cluster-wide filtering |
| **Pipeline stage** | Place between Fluentd/Vector and your platform | Existing log pipeline integration |

For MVP, the simplest approach is to run LogSlash as a standalone process and point your log shippers' output to `http://<logslash-host>:3100/logs`.

---

## Windows Build Guide

### Why the linker error happens

On Windows, the default Rust MSVC toolchain uses Microsoft's `link.exe` linker. This linker needs to know where system libraries (`dbghelp.lib`, `kernel32.lib`, etc.) are located via the `LIB` environment variable. When you run `cargo build` from a regular terminal, these paths aren't set.

### Fix (Recommended)

**Step 1** — Install Visual Studio Build Tools with the C++ workload:

```powershell
winget install Microsoft.VisualStudio.2022.BuildTools `
  --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

**Step 2** — Build from a Developer Command Prompt, or source the environment first:

```powershell
# Option A: Use "Developer PowerShell for VS 2022" from the Start Menu

# Option B: Source vcvars64 manually before building
cmd /c "\"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat\" >nul 2>&1 && cargo build --release"
```

**Step 3** — Verify:

```powershell
# Check the binary was produced
ls target\release\logslash.exe

# Run it
.\target\release\logslash.exe --help
```

### Validation commands

```powershell
# Check Rust toolchain
rustup show

# Check that link.exe is findable
where.exe link.exe

# Check LIB paths include Windows SDK
echo %LIB%
# Should contain paths like:
#   ...\Windows Kits\10\Lib\10.0.xxxxx.0\um\x64
#   ...\Windows Kits\10\Lib\10.0.xxxxx.0\ucrt\x64
#   ...\MSVC\14.xx.xxxxx\lib\x64
```

### Alternative: GNU toolchain

If you prefer to avoid Visual Studio entirely:

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu
rustup default stable-x86_64-pc-windows-gnu
cargo build --release
```

> **Note:** The GNU toolchain bundles its own linker (MinGW ld) and doesn't need Visual Studio. The produced binary is functionally identical. The tradeoff: slightly larger binaries and no native Windows debugging symbols.

---

## Why LogSlash Exists

Observability is critical infrastructure. But most observability spend is wasted on duplicate noise that no one looks at.

Teams accept this because the alternative — manually tuning log levels across hundreds of services — doesn't scale and requires ongoing coordination. LogSlash provides an infrastructure-level solution: drop it in front of your log pipeline and reduce ingested volume without touching application code.

**No application changes. No SDK integration. No agent installation. One proxy.**

---

## Roadmap

- [ ] YAML/TOML configuration file support
- [ ] Prometheus metrics endpoint (`/metrics`)
- [ ] Pattern allowlist / blocklist rules
- [ ] Multi-tenant mode with per-tenant thresholds
- [ ] Kafka / OTLP / Syslog input adapters
- [ ] WebAssembly filter plugins
- [ ] Distributed mode (shared state across replicas)
- [ ] Helm chart for Kubernetes deployment

---

## License

MIT

---

*Built with Rust, Tokio, and Axum. Designed for production-scale log pipelines.*
