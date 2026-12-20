# Transfer performance checks

## Windows alternate-route recovery test

`real_tls_parallel_segments_resume_after_a_dropped_connection` injects a dropped segment connection on the first TCP listener and supplies a second loopback TCP port with the same receiver UUID, TLS identity, inbox, and segment checkpoint registry. The sender must reach the alternate port, query the existing session/checkpoint state, finish the segmented file, and match the receiver's final BLAKE3 hash. Run it without `DOSEND_LOOPBACK_BENCHMARK` to inject the interruption. Both ports bind to `127.0.0.1`; this validates route switching in one Windows process, not physical LAN interface failover.

## Windows loopback measurements

Dosend includes reproducible real-TLS loopback workloads alongside the integration tests. They use generated temporary files, the production sender and receiver, normal certificate pinning, and actual disk finalization. They do not use a mock transport or emulate LAN latency.

Run from the repository root in PowerShell:

```powershell
$env:DOSEND_LOOPBACK_BENCHMARK = "1"
cargo test --workspace --offline real_tls_sender_reuses_bounded_worker_connections_across_files -- --nocapture --test-threads=1
cargo test --workspace --offline real_tls_parallel_segments_resume_after_a_dropped_connection -- --nocapture --test-threads=1
Remove-Item Env:\DOSEND_LOOPBACK_BENCHMARK
```

The first workload sends 20 files of 300 KiB each through the pooled adaptive workers and reports payload bytes, elapsed time, MiB/s and accepted sockets. The second sends a 128 MiB sparse file using parallel segments and reports the same throughput fields. Setting the environment variable disables that test's injected disconnect so its timing measures a normal segmented send; without the variable the test exercises recovery after a dropped connection.

Each result line begins with `DOSEND_LOOPBACK_BENCH`. The timings include source reading/hashing, TLS transfer, receiver verification and publication, but exclude UI rendering. Run tests serially as shown to keep the global adaptive concurrency state predictable. Remove any leftover temporary test directories if a test is force-stopped.

One Windows run on 2026-12-07 reported 6,144,000 bytes in 47 ms (123.54 MiB/s, 5 sockets) for pooled files and 134,217,728 bytes in 476 ms (268.69 MiB/s, 6 sockets) for segmented transfer. The 128 MiB source was sparse/zero-filled. These are single-run loopback observations without a captured pre-change baseline.

## Interpretation and limits

These are loopback integration measurements on the current Windows host, not LAN benchmarks. They cannot establish Wi-Fi/Ethernet throughput, cross-device storage performance, Android performance, or a before/after improvement: no pre-change benchmark was captured. Network throughput, CPU, memory and storage metrics beyond elapsed throughput and connection count are not currently collected. Do not use the reported MiB/s as a product performance claim.

Directory workloads, thousands-of-small-files, mixed workloads, constrained receivers and concurrent sessions still need a dedicated LAN benchmark environment before tuning production defaults.
