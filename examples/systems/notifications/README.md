# Notification delivery system (buggy vs. idempotency key)

A multi-worker notification queue modeled as a Stone state machine. Two workers (`W1`, `W2`) pull a job from a queue (`CLAIM`), deliver the notification to an external provider (`SEND`), and then mark the job `SENT` in the database (`MARK_SENT`). A worker may `CRASH` at any point, losing its local state and returning an unfinished job to `QUEUED` for retry.

## 1. The bug (`buggy.stone`)

Without an idempotency key at the external provider, a crash between `SEND` and `MARK_SENT` causes the job to be retried and delivered a second time.

`@invariant(init=init, step=step, depth=5)` searches every interleaving of up to 5 events from `init` and reports the shortest counterexample trace:

```bash
stone check examples/systems/notifications/buggy.stone --root examples
```

```text
[invariant-failed] Error: invariant `no_duplicate_notifications` fails after 5 steps
     ╭─[ systems/notifications/buggy.stone:106:5 ]
     │
 106 │     assert s.deliveries <= 1, "duplicate notification delivered"
     │     ──────────────────────────────┬─────────────────────────────
     │                                   ╰─────────────────────────────── this assert fails
     │
     │ Note 1: message: duplicate notification delivered
     │
     │ Note 2: trace:
     │           0. init -> State(db_status=QUEUED, w1_claimed=False, w1_sent=False, w2_claimed=False, w2_sent=False, deliveries=0)
     │           1. ev = Event(worker=W1, action=CLAIM) -> State(db_status=IN_PROGRESS, w1_claimed=True, w1_sent=False, w2_claimed=False, w2_sent=False, deliveries=0)
     │           2. ev = Event(worker=W1, action=SEND) -> State(db_status=IN_PROGRESS, w1_claimed=True, w1_sent=True, w2_claimed=False, w2_sent=False, deliveries=1)
     │           3. ev = Event(worker=W1, action=CRASH) -> State(db_status=QUEUED, w1_claimed=False, w1_sent=False, w2_claimed=False, w2_sent=False, deliveries=1)
     │           4. ev = Event(worker=W1, action=CLAIM) -> State(db_status=IN_PROGRESS, w1_claimed=True, w1_sent=False, w2_claimed=False, w2_sent=False, deliveries=1)
     │           5. ev = Event(worker=W1, action=SEND) -> State(db_status=IN_PROGRESS, w1_claimed=True, w1_sent=True, w2_claimed=False, w2_sent=False, deliveries=2)
─────╯
14 queries: 13 proved, 1 failed, 0 unknown
```

## 2. The fix (`fixed.stone`)

`fixed.stone` adds `provider_seen: Bool` to model an idempotency key stored by the external provider: the first `SEND` delivers once and records the key (`send-first`), while any retry sees the key and returns OK without delivering again (`send-dedup`).

Strengthening the invariant with `assert s.deliveries == 0 or s.provider_seen` lets `stone check` prove `no_duplicate_notifications` **by induction** for all trace lengths and every worker interleaving (no `depth=` bound needed):

```bash
stone check examples/systems/notifications/fixed.stone --root examples
```

```text
proved: no_duplicate_notifications
15 queries: 15 proved, 0 failed, 0 unknown
```

## 3. Replaying scenarios

Replay the crash-and-retry scenario from `init` through `step` with `--replay --trace`:

```bash
stone run examples/systems/notifications/fixed.stone step --replay \
  --input examples/systems/notifications/crash_retry.json --root examples --trace
```

The final JSON state shows `"db_status": "SENT"`, `"provider_seen": true`, and `"deliveries": 1` (while `buggy.stone` produces `"deliveries": 2`).

Run the `test` blocks in both files:

```bash
stone test examples/systems/notifications/buggy.stone examples/systems/notifications/fixed.stone --root examples
```
