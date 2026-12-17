---
title: Spend leftover AI allowance on law work
description: >
  Managed by a Kimaki routine in channel 1581754883340509406 (every 6 hours, with a
  --pre-run usage check). Do not move or delete this file without also updating the
  routine (kimaki routine list / kimaki routine edit).
---

# Spend leftover AI allowance on law work

A weekly AI allowance resets in about a day and still has unused percent. Spend it on
**Stone law work**: implement open boxes of `std/law/us/TODO.md` and `std/law/it/TODO.md`,
review them, and add checked findings to `docs/errors.md`. The goal, over many weeks, is
full coverage of US and Italian law in `std/law/`, with evidence for each reported defect.

The usage check output is at the end of the prompt. It lists every weekly allowance and a
`Due:` line. To read it again: load the `ai-subscriptions-usage` skill and run
`bun ~/.config/opencode/private-skills/skills/ai-subscriptions-usage/sdk.ts --summary`.

```text
pre-run --due 18-24 ─▶ this session (coordinator, astra)
                          │ budget per due allowance, from the ledger below
                          ▼
              wave: ≤ 4 worker threads ──▶ kimaki session wait ──▶ usage check again
                          ▲                                          │
                          └──────── allowance left, reset ≥ 3 h ◀────┘
                                                                     ▼
                                             ledger row + report in this thread
```

## 1. Which allowance pays for which work

Spend only the allowances on the `Due:` line, plus Antigravity groups whose window has not
started (`window not started`). Leave the others for Tommy.

| Due allowance | Worker agent (`kimaki send --agent`) | Work |
| --- | --- | --- |
| openai · Plan | `astra` | implement boxes (project decision: astra writes law) |
| claude · All models | `opus` | review finished slices; implement boxes when no review is waiting |
| claude · Fable | none | part of All models; do not budget it twice |
| antigravity · Gemini Models | `neon` | review finished slices; coverage audits (add missing boxes) |
| antigravity · Claude and GPT models | `neon` with `--model 'antigravity/claude-opus-5-5'` | same as Gemini |

`neon` workers run Google's Antigravity harness. They do not see `AGENTS.md`, skills or Kimaki
instructions, so their prompt must be complete, and they must not start other threads.
At most 2 `neon` workers at once: Antigravity also has a five-hour limit.

## 2. Budget

- **Spendable** = remaining percent − 5 (a reserve for Tommy's own work until the reset).
- **Cost per task**: the median "points per task" of ledger rows with the same allowance,
  agent and size (skip `mixed` rows). With no rows yet, use S = 2, M = 4, L = 7 points for `astra` and `opus`, and 3 for
  any `neon` review. These first numbers are guesses; the waves correct them.
- **First wave**: tasks worth at most half the spendable points, at most **4 active
  `Law:` and `Review:` threads** in total (the machine runs Z3 for each `stone check`).
  Count the threads of other runs too: runs for different allowances can overlap.
- Later waves use the measured cost. Stop when the spendable points are below the cost of
  one more task, or the reset is less than 3 hours away.

## 3. Pick tasks

1. Read both TODO files. Read `kimaki session list --active` and skip any box whose cite
   is in the title of an active `Law:` or `Review:` thread.
2. Prefer **P1** boxes, then M, then S and L. Alternate US and Italian boxes.
3. In one wave, give each worker a box in a **different folder**, so two workers never
   write the same Stone module. Shared files (`TODO.md`, `tests.stone`, `docs/errors*`)
   are edited with small edits.
4. A review task is a checked box whose line does not end with `Reviewed <date>.`
   Start reviews only with a due allowance that may review (table in step 1). When only
   OpenAI is due, reviews wait for a later run; the box stays unmarked, so it is not lost.
5. When both TODO files have few open boxes, give an audit task: pick one act from
   "Find the law and audit coverage", compare its index with the checked slices, and add
   one box per missing decision.

## 4. Start workers

Name threads `Law: <cite>` and `Review: <cite>`. Run them in this checkout, never in a
worktree: every worktree compiles Z3 again for several minutes. Pass
`--parent-session $OPENCODE_SESSION_ID`, never `--user`.

```bash
kimaki send --channel 1581754883340509406 --name 'Law: Labor Code §§510, 511' --agent astra \
  --parent-session "$OPENCODE_SESSION_ID" --prompt '<implement prompt>'
```

**Implement prompt** (fill the brackets):

> Implement one box of `<std/law/us/TODO.md>`, quoted here: `<the box line>`.
> Read `AGENTS.md` first and follow "Law work" and "Workflow for agents".
> - Read the official text in force on the dates you model. Cite and quote it in every rule.
> - Compute every expected value by hand before you run `stone run` or `stone test`.
> - Reusable rules go in `std/law/<us|it>/...`; runs go in `test` blocks of the folder's `tests.stone`.
> - `stone check` must pass on your files. Every finding needs `@expect(kind, reason)` with the legal analysis.
> - Quote the applicable provisions and give a concrete case. Check exceptions, amendments and the model first. Keep policy effects such as cliffs and marriage penalties in ordinary tests. Never count them or violations of invented properties as errors.
> - Record only defects the official text demonstrates in `docs/errors.md` and in `docs/errors/<us.md|it-tax.md|it-codes.md>`, in the same format, marked Confirmed or Corrected. Update the counts at the top. Do not add unchecked candidates.
> - Language limits go in the `ISSUES.md` of the nearest pack. Do not change the compiler.
> - Check the box and add your paths. Run `cargo test --test checks` once at the end. If it fails in files you did not touch, report it and do not fix it.
> - Do not commit, push or start other threads. End with the files you changed and the findings you added.
> - Other workers edit this checkout at the same time. Never revert, format or stage files you did not change.

**Review prompt** (for `neon`, add first: "Read `AGENTS.md`. You run without other instructions."):

> Review the Stone law slice `<cite>` written in thread `<thread URL>` (read it with
> `kimaki session read <thread URL> --full` if you can, else use `git status` and the box paths).
> - Check each cite and quote against the official text for the modeled dates.
> - Recompute the expected values in the `test` blocks by hand. Check boundary cases at every threshold.
> - Check each `@expect` reason and each new entry in `docs/errors.md`. Remove unsupported assumptions and policy outcomes from the report and counts. Keep accurate calculations and boundary tests.
> - Fix what is wrong. Run `stone check` and `stone test` on the files.
> - Then append ` Reviewed <YYYY-MM-DD>.` to the box line in the TODO file.
> - Do not commit or push: other workers edit the same TODO and findings files. End with the files you changed and what you fixed or withdrew.

## 5. Wait and measure

Wait for a whole wave in one shell call (shell timeout 4 h). The output is the full
conversation of each worker, so write it to a file and read only the status lines:

```bash
kimaki session wait <session ids> --timeout 4h > "$TMPDIR/law-$OPENCODE_SESSION_ID-<wave>.md" 2>&1
grep '^=== ' "$TMPDIR/law-$OPENCODE_SESSION_ID-<wave>.md"
bun ~/.config/opencode/private-skills/skills/ai-subscriptions-usage/sdk.ts --summary
```

Start no new wave while a worker of this run is still running. When an implementer
finishes, start its reviewer in the next wave if a due allowance may review. A worker that ended
with an error or a question: read it, answer or note it in the report, do not retry it
more than once.

Add one ledger row per allowance, agent and wave: points used = remaining before −
remaining after, divided by the tasks. Write the size (S, M, L, review, audit), or `mixed`
when the wave gave that agent tasks of different sizes. Meters show whole percents, so a
0 delta means "below 1 point", not free. Tommy's own use in the same hours makes the
number high; the median over many rows absorbs that.

## 6. Report

Post a short report in this thread: allowances before and after, threads started (with
links), boxes checked, findings added, failures. Mention <@535922349652836367> only when
something needs a decision or failed. If the check of one provider failed (an `ERROR`
line: Chrome, Playwriter or `agy`), spend only the healthy due allowances and report the
failure in a callout.

Nobody commits in this routine: workers share `TODO.md` and `docs/errors*`. Tommy commits
the reviewed slices (the `commit` skill splits them by goal). Do not push, do not merge branches, do not change billing or buy credits, and do not
edit this routine's schedule unless the timing is wrong.

## Ledger

| date (UTC) | allowance | agent | size | tasks | left before % | left after % | points per task |
| --- | --- | --- | --- | --- | --- | --- | --- |
