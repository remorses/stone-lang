# Profiling Stone

`--profile` shows where a `stone run`, `check` or `test` spends its time: which phases run one
after the other, how parallel each phase is, and how much of a solver query is Z3. Spans go to
the local [Strada](https://strada.sh) project `local-stone`; nothing leaves the machine.

```bash
strada dev                                   # local Strada server, once per machine
stone check laws/us-tax --root laws/us-tax --no-cache --profile
# profile: strada traces view 32f79ab518e14c977ea2845c5f95056b -p local-stone
strada traces view 32f79ab518e14c977ea2845c5f95056b -p local-stone
```

Use `--no-cache` to measure the solver; with a warm cache most queries are cache reads.

## Spans

```
stone                  command, files
└─ compile             lib.rs compile_files
   ├─ load
   │  └─ parse         module, bytes            (loader.rs, one per module)
   ├─ typecheck        modules                  (typeck::lower)
   └─ call_graph
└─ analyze             units, queries           (analysis::analyze_files)
   ├─ encode           definitions
   │  └─ encode.unit   unit                     (parallel_map, all cores)
   ├─ plan
   ├─ solve            queries
   │  └─ query         unit, label              (solver threads)
   │     └─ solver.answer   source=z3|cache|replay, rlimit, bytes
   │        └─ solver.worker  rlimit            (`stone __solve` child process, via TRACEPARENT)
   ├─ explore
   └─ invariants
```

Every span has `thread.id` and `thread.name`; every process has `process.pid`. The exporter is
`src/otlp_json.rs`, vendored from Strada's
[example-rust](https://github.com/remorses/strada/tree/main/example-rust) (deps: `tracing`,
`tracing-subscriber`). Without `--profile` no subscriber is installed and the span macros cost
nothing measurable.

## Reading a profile

All queries run with `strada query -p local-stone "..."`. Replace `X` with the trace id.

**Phases in order:**

```sql
SELECT SpanName,
       round((toUnixTimestamp64Nano(Timestamp) - (SELECT min(toUnixTimestamp64Nano(Timestamp)) FROM otel_traces WHERE TraceId = 'X')) / 1e6, 1) AS start_ms,
       round(Duration / 1e6, 1) AS ms
FROM otel_traces
WHERE TraceId = 'X' AND SpanName IN ('compile', 'load', 'typecheck', 'call_graph', 'analyze', 'encode', 'plan', 'solve', 'explore', 'invariants')
ORDER BY Timestamp
LIMIT 20
```

```
SPANNAME    START_MS  MS
compile     0.8       8.6
load        0.9       4.1
typecheck   5         4.2
call_graph  9.3       0.1
analyze     9.4       367.8
encode      9.6       21.3
plan        30.9      0.6
solve       31.5      310.7
explore     342.3     0
invariants  375.5     0
```

**Parallelism per phase** (busy time of the children / wall time):

```sql
SELECT p.SpanName AS phase, round(p.Duration / 1e6, 1) AS wall_ms, round(sum(c.Duration) / 1e6, 1) AS busy_ms,
       round(sum(c.Duration) / p.Duration, 2) AS parallelism, uniqExact(c.SpanAttributes['thread.id']) AS threads
FROM otel_traces AS p
INNER JOIN otel_traces AS c ON c.ParentSpanId = p.SpanId
WHERE p.TraceId = 'X' AND c.TraceId = 'X' AND p.SpanName IN ('compile', 'load', 'analyze', 'encode', 'solve')
GROUP BY p.SpanId, p.SpanName, p.Duration
ORDER BY wall_ms DESC
LIMIT 10
```

```
PHASE    WALL_MS  BUSY_MS  PARALLELISM  THREADS
analyze  367.8    332.6    0.9          1
solve    310.7    3382.4   10.88        18
encode   21.3     169.5    7.96         18
compile  8.6      8.4      0.98         1
load     4.1      3.5      0.86         1
```

**Z3 time against the rest of a query:**

```sql
SELECT round(quantile(0.5)(a.Duration) / 1e6, 1) AS answer_p50_ms,
       round(quantile(0.5)(w.Duration) / 1e6, 1) AS z3_p50_ms,
       round(quantile(0.5)(toInt64(a.Duration) - toInt64(w.Duration)) / 1e6, 1) AS overhead_p50_ms
FROM otel_traces AS a
INNER JOIN otel_traces AS w ON w.ParentSpanId = a.SpanId AND w.TraceId = a.TraceId
WHERE a.TraceId = 'X' AND a.SpanName = 'solver.answer' AND w.SpanName = 'solver.worker'
LIMIT 1
```

```
ANSWER_P50_MS  Z3_P50_MS  OVERHEAD_P50_MS
17.8           4.9        11.4
```

**Slowest functions:**

```sql
SELECT SpanAttributes['unit'] AS unit, count() AS queries, round(sum(Duration) / 1e6) AS query_ms, round(max(Duration) / 1e6) AS max_ms
FROM otel_traces
WHERE TraceId = 'X' AND SpanName = 'query'
GROUP BY unit
ORDER BY query_ms DESC
LIMIT 10
```

Over many runs: `strada traces stats -p local-stone --root stone --since 1d`.

## Findings (laws/us-tax, no cache, 2026-12-14, 18 cores, debug build)

- Front end (load, parse, type check) is 8.6 ms of 377 ms. Not worth parallelizing yet.
- `encode` already runs on all cores (7.96x).
- `solve` is 82% of the run and runs at 10.88x on 18 threads.
- A query takes 17.8 ms at the median, of which Z3 is 4.9 ms. The other 11.4 ms is outside Z3:
  starting a `stone __solve` process, piping the script, and reading the answer. Long-lived
  workers (see "Checker speed" in AGENTS.md) would remove most of it for small queries. Part
  of the gap is the profile itself (each worker exports its spans at exit), so confirm with
  `hyperfine` on a build with persistent workers.

## Notes

- `STONE_PROFILE_ENDPOINT` sends spans to another OTLP JSON receiver. The default is
  `http://127.0.0.1:7872/local-stone`. `OTEL_EXPORTER_OTLP_ENDPOINT` is ignored on purpose.
- If the shell exports `TRACEPARENT`, the root span gets a parent outside the project and
  `--root stone` finds nothing. Run with `env -u TRACEPARENT stone ... --profile`.
- A worker killed by the hard wall clock (`exit 124`) loses its spans; the parent's
  `solver.answer` span still has the full duration.
- For hot functions inside a phase use a sampling profiler: `samply record ./target/debug/stone check ...`.
