# Performance and regression evidence

[Testing guide](../TESTING.md) · [Architecture](../ARCHITECTURE.md)

## Reproduce a resource sample

Use a release build and PowerShell 7. For a snapshot of the current session, run `.\tools\measure.ps1 -Seconds 15`. To run the five-scenario benchmark, exit DeskNest through its tray first. Then run

~~~powershell
cargo build --locked --release
.\tools\benchmark.ps1 -Seconds 10
~~~

The [benchmark](../tools/benchmark.ps1) creates 10,000 empty text files under a fresh `target/benchmark-<id>` tree, starts a separate release copy per scenario and waits five seconds before sampling. It stops only the process it launched for each scenario. The script prints the directory containing the JSON and fixtures. Keep them local.

[Sampling](../tools/measure.ps1) reports process CPU time over the interval and endpoint snapshots for memory, handles, threads and I/O rates. Private working set measures resident private pages. Private Bytes measures committed private memory. GPU counters cover dedicated and shared usage. Do not add shared GPU memory to the process working set. A missing counter is unknown, not zero.

For comparisons record the revision, Windows build, GPU, DPI, display count, fence count, file mix, icon settings and sampling duration. Report DeskNest separately from an already running Everything client and service. To claim incremental cost, also measure a comparable baseline with Everything absent. Do not trim working sets or infer long-term stability from short runs.

## 0.1.5 scrolling

One local Windows x64 session, 2160 × 1440 at 60 Hz, 150% scaling, light theme, one 394 × 318 fence, 36 logical pixel icons, 128 cache entries. A temporary instrumented release build warmed up for two seconds. It injected downward GPUI wheel events of three lines each for four seconds. Latency is time to the next fence render call. Display presentation was outside the measurement.

| Sample | Events | Median | P95 | Placeholder draws |
| --- | ---: | ---: | ---: | ---: |
| 0.1.4, 1,500 text files | 128 | 16.49 ms | 30.37 ms | 434 |
| 0.1.5, same directory | 129 | 7.45 ms | 15.62 ms | 0 |
| 0.1.5, 500 folders and 1,000 documents | 129 | 7.85 ms | 19.63 ms | 0 |

Each missing visible image in a multi-row draw counted separately, including repeat draws. In both newer samples, one more render occurred over four seconds starting half a second after input stopped. The temporary probe is separate from the resource scripts. These samples do not establish cold-cache behavior for unique application icons or network folders.

The preview passed 21 default tests and the hover, removal and scroll lifecycle cases. The layer test used hidden Win32 windows for 20 raise and restore cycles. It cannot establish flicker-free Show desktop behavior on a real shell. The scroll case used 501 items and simulated GPUI input. See [manual checks](../TESTING.md#manual-checks).

## Historical memory sample, 0.1.2

These numbers predate the new icon and scrolling implementation. Windows 11 x64 release build, 128 cache entries per fence, five seconds of warm-up, approximately ten seconds per sample. The folded scenario started folded. All memory values are MiB.

| Scenario | Private working set | Private Bytes | GPU dedicated / shared | Handles | Threads | CPU seconds / elapsed |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| One empty fence | 34.00 | 61.83 | 0 / 21.10 | 408 | 14 | 0.03125 / 10.02 |
| Three, one with 10,000 files | 56.49 | 85.08 | 0 / 45.22 | 456 | 20 | 0.171875 / 10.00 |
| Same three, folded | 38.44 | 66.35 | 0 / 23.34 | 421 | 13 | 0.125 / 10.02 |
| Six, one with 10,000 files | 78.73 | 107.59 | 0 / 68.40 | 492 | 23 | 0.171875 / 10.00 |
| Empty fence and settings | 51.06 | 78.94 | 0 / 39.65 | 418 | 14 | 0.046875 / 10.01 |

Endpoint process I/O rates were zero. In the three-fence sample the already running Everything processes used 270.77 MiB private working set and 315.99 MiB Private Bytes. Combined values were 327.26 and 401.07 MiB. No global query or cold indexing run was performed.

## Earlier regressions

- **0.1.4** exercised startup path changes under an isolated key and delayed pointer leave events across two GPUI windows. Physical mouse speeds and mixed-DPI transitions remain open.
- **0.1.3** moved Shell actions off the GPUI thread following a reentrant borrow failure. Menu dispatch, target paths, thread separation, missing paths and a simulated tray retry passed. Third-party Shell extensions can differ.
- **0.1.2** covered cross-volume migration, locked sources, changed identities, alternate streams, nonempty destinations, overlap checks and retained mappings. Fifteen panel open/close cycles showed stable sampled handle counts in two runs with different baselines.
- **0.1.1** tested the last-fence removal flow. One empty fence measured 34.28 MiB private working set and 62.19 MiB Private Bytes.
- **0.1.0** tested the 200-result Everything limit. A development session measured 84.96 MiB private working set with search open and 83.93 MiB after closing. UI automation was active. Those readings cannot isolate the cost of search.
