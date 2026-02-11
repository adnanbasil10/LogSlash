#!/usr/bin/env python3
"""
LogSlash — Dummy Log Generator

Sends realistic bursts of log traffic to a LogSlash instance for testing
deduplication and filtering behavior.

Usage:
    python generate_logs.py --url http://localhost:3100/logs --count 1000 --batch-size 50
"""

import argparse
import json
import random
import time
import urllib.request
import urllib.error

# High-frequency patterns (will trigger dedup)
NOISY_PATTERNS = [
    "Connection timeout to db-replica-{n} after {ms}ms",
    "Health check passed for service-{n}",
    "Cache miss for key user:{n}:session",
    "Retrying request to api-gateway, attempt {n}",
    "Slow query detected: SELECT * FROM logs WHERE id = {n} ({ms}ms)",
]

# Low-frequency patterns (variety)
RARE_PATTERNS = [
    "Deployment v2.{n}.0 rolling out to cluster-east",
    "Schema migration #00{n} completed successfully",
    "New feature flag 'dark-mode-v{n}' enabled for 10% rollout",
    "Certificate renewal for *.logslash.io scheduled",
    "Backup snapshot {n} uploaded to S3",
]

ERROR_PATTERNS = [
    "ERROR Disk usage critical: /var/log at 95% capacity",
    "ERROR Out of memory on worker-{n}: killed process logslash-agent",
    "ERROR TLS handshake failed with upstream proxy-{n}",
    "ERROR Database connection pool exhausted ({n}/50 connections)",
]

WARN_PATTERNS = [
    "WARN Memory usage above 80% on node-{n}",
    "WARN Request latency p99 exceeded 500ms ({ms}ms)",
    "WARN Rate limit approaching for tenant-{n}: 9500/10000 RPM",
]


def generate_log_line():
    """Generate a single log line with weighted level distribution."""
    roll = random.random()
    n = random.randint(1, 20)
    ms = random.randint(50, 5000)

    if roll < 0.05:
        # 5% ERROR
        template = random.choice(ERROR_PATTERNS)
    elif roll < 0.15:
        # 10% WARN
        template = random.choice(WARN_PATTERNS)
    elif roll < 0.20:
        # 5% rare INFO
        template = random.choice(RARE_PATTERNS)
    else:
        # 80% noisy INFO (will trigger dedup)
        template = random.choice(NOISY_PATTERNS)

    return template.format(n=n, ms=ms)


def send_batch(url, logs):
    """Send a batch of logs as a JSON array via HTTP POST."""
    payload = json.dumps([{"message": log} for log in logs]).encode("utf-8")
    req = urllib.request.Request(
        url,
        data=payload,
        headers={"Content-Type": "application/json"},
        method="POST",
    )

    try:
        with urllib.request.urlopen(req, timeout=10) as resp:
            body = json.loads(resp.read().decode("utf-8"))
            return body
    except urllib.error.URLError as e:
        print(f"  [!] Request failed: {e}")
        return None


def main():
    parser = argparse.ArgumentParser(description="LogSlash dummy log generator")
    parser.add_argument(
        "--url",
        default="http://localhost:3100/logs",
        help="LogSlash ingest endpoint (default: http://localhost:3100/logs)",
    )
    parser.add_argument(
        "--count", type=int, default=1000, help="Total log lines to send (default: 1000)"
    )
    parser.add_argument(
        "--batch-size", type=int, default=50, help="Logs per HTTP request (default: 50)"
    )
    parser.add_argument(
        "--delay", type=float, default=0.1, help="Seconds between batches (default: 0.1)"
    )
    args = parser.parse_args()

    print(f"LogSlash Log Generator")
    print(f"  Target:     {args.url}")
    print(f"  Total logs: {args.count}")
    print(f"  Batch size: {args.batch_size}")
    print(f"  Delay:      {args.delay}s")
    print()

    total_received = 0
    total_passed = 0
    total_dropped = 0
    batches_sent = 0
    start_time = time.time()

    for i in range(0, args.count, args.batch_size):
        batch_count = min(args.batch_size, args.count - i)
        logs = [generate_log_line() for _ in range(batch_count)]
        result = send_batch(args.url, logs)

        if result:
            total_received += result.get("received", 0)
            total_passed += result.get("passed", 0)
            total_dropped += result.get("dropped", 0)
            batches_sent += 1
            pct = (
                round(total_dropped / total_received * 100, 1) if total_received > 0 else 0
            )
            print(
                f"  Batch {batches_sent}: "
                f"sent={batch_count} "
                f"passed={result.get('passed', 0)} "
                f"dropped={result.get('dropped', 0)} "
                f"| Running: {pct}% reduction"
            )

        if args.delay > 0:
            time.sleep(args.delay)

    elapsed = time.time() - start_time
    reduction_pct = round(total_dropped / total_received * 100, 1) if total_received > 0 else 0

    print()
    print(f"{'=' * 50}")
    print(f"  RESULTS")
    print(f"{'=' * 50}")
    print(f"  Total received : {total_received}")
    print(f"  Total passed   : {total_passed}")
    print(f"  Total dropped  : {total_dropped}")
    print(f"  Reduction      : {reduction_pct}%")
    print(f"  Elapsed        : {elapsed:.2f}s")
    print(f"  Throughput     : {total_received / elapsed:.0f} logs/sec")
    print(f"{'=' * 50}")


if __name__ == "__main__":
    main()
