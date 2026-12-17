---
title: Concrete cases, symbolic properties and exploration
description: Replace @check and @explore without changing which work each command runs.
---

# Tests and exploration

**Decision:** use `test` for assertions and standalone `explore` for bounds. Finding an extremum does not require an expected answer. Keep concrete cases under `stone test` and symbolic work under `stone check`. A separate explore command is outside this change.

## Migration

Replace `@check` and the following `def` with `test`. Replace `@explore` and `def` with `explore`. Both changes break old source. Keep stacked expectations, qualified names and callable objectives. Leave `@invariant` on `def`.

```stone
for hours, expected in [(40, $800), (45, $950)]:
    test "weekly pay":
        assert weekly_pay(hours, $20) == expected

test covers_straight_time(hours: Number, rate: Money):
    assume 0 <= hours <= 168
    assume rate >= $7.25
    assert weekly_pay(hours, rate) >= hours * rate

explore weekly_range(hours: Number) -> Money:
    assume 40 <= hours <= 45
    return weekly_pay(hours, $20)
```

See [the specification](spec.md) sections 9 and 11 for the semantics. Match generated cases by their indexed labels. The row syntax is local to compile-time test tables.

## Verification

- [x] The mixed file passed both rows. Filtering `[1]` ran one case. `stone check` proved `covers_straight_time` and found $800 and $950. `tests/stone_test.rs` verifies both removed decorators.
- [x] All 593 properties and 6 objectives retained their names and signatures. `cargo test` and the website build passed.
- [x] An isolated `wasm-target` build listed both concrete cases, ran `[1]`, exported `weekly_range` but not the property, and built a bundle.

## When merging `wasm-target`

- [ ] Coordinate with `wasm-target`, including its working-tree playground and `Workspace` changes beyond `be467c9`. Reconcile shared compiler changes once. Rebuild source-bearing bundles, runtime and playground assets together. Verify old source gets migration guidance.
- [ ] Keep `src/bundle.rs` export selection equivalent: callable objectives remain eligible, properties and invariants stay hidden. Check explicit and default exports. `stone_open`, `stone_test` and `Workspace.test(filter)` must list or run only concrete cases.
- [ ] Verify `wasm/src/lib.rs`, `wasm/js/stone.ts`, `tests/wasm-conformance.ts` and `tests/examples.rs` on mixed source. Compare native and Node results and filters. Run a downloaded bundle. Keep Z3 out of the browser runtime.
- [ ] Update CodeMirror, playground examples, shared-source diagnostics and the WebAssembly guide. In the browser, show “Run concrete tests” and point symbolic users to native `stone check`. A symbolic-only file must not display a proof success.
