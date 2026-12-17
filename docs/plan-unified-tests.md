---
title: Concrete cases and symbolic properties
description: Use test for concrete cases and symbolic properties.
---

# Tests

**Decision:** `stone test` runs quoted cases. `stone check` verifies named properties.

## Migration

Replace `@check` and the following `def` with `test`. Keep stacked expectations and qualified names. Leave `@invariant` on `def`. For a former `explore` objective, use a typed `def` to calculate one result or a named property to check a proposed bound.

```stone
for hours, expected in [(40, $800), (45, $950)]:
    test "weekly pay":
        assert weekly_pay(hours, $20) == expected

test covers_straight_time(hours: Number, rate: Money):
    assume 0 <= hours <= 168
    assume rate >= $7.25
    assert weekly_pay(hours, rate) >= hours * rate
```

See [the specification](spec.md) sections 9 and 11 for the semantics. Match generated cases by their indexed labels. The row syntax is local to compile-time test tables.

## Verification

- [x] The mixed file passed both rows. Filtering `[1]` ran one case. `stone check` proved `covers_straight_time`.
- [x] All 593 migrated properties retained their names and signatures. `cargo test` and the website build passed.
- [x] An isolated `wasm-target` build listed both concrete cases, ran `[1]`, and built a bundle.

## When merging `wasm-target`

- [ ] Coordinate with `wasm-target`, including its working-tree playground and `Workspace` changes beyond `be467c9`. Reconcile shared compiler changes once. Rebuild source-bearing bundles, runtime and playground assets together. Verify old source gets migration guidance.
- [ ] Keep `src/bundle.rs` export selection equivalent: properties and invariants stay hidden. Check explicit and default exports. `stone_open`, `stone_test` and `Workspace.test(filter)` must list or run only concrete cases.
- [ ] Verify `wasm/src/lib.rs`, `wasm/js/stone.ts`, `tests/wasm-conformance.ts` and `tests/examples.rs` on mixed source. Compare native and Node results and filters. Run a downloaded bundle. Keep Z3 out of the browser runtime.
- [ ] Update CodeMirror, playground examples, shared-source diagnostics and the WebAssembly guide. In the browser, show “Run concrete tests” and point symbolic users to native `stone check`. A symbolic-only file must not display a proof success.
