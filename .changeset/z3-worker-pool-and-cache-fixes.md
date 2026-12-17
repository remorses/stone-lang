---
'stone': patch
---

Improve `stone check` solver speed, determinism, and caching:

- Reuse a pool of persistent `stone __solve` worker processes (one fresh Z3 context per query, recycled after 512 queries or on OOM/timeout) and skip `(get-value ...)` on `unsat`/`unknown` queries.
- Classify Z3 timeouts, resource limits, and memory exhaustion from parsed S-expressions and `(:rlimit n)` instead of raw substring matching, fixing a bug where witnesses or parameter names containing `timeout` were marked timed out and never cached.
- Surface Z3 setup option errors instead of discarding them, interrupt stuck queries with `Z3_interrupt` before `_exit(124)`, pin deterministic Z3 random seeds (`0`), and hash cache and `--merge` keys with SHA-256.
