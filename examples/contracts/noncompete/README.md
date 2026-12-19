# One noncompete, two laws

> In return for the agreed payment, the employee will not sell competing payroll software in the city where they worked for 48 months after leaving.

[The clause](clause.stone) is written once. The law of the workplace overrides it with `@amends`, one file per jurisdiction. Assume a written agreement, an ordinary employee and no sale of a business:

- [Italy, art. 2125](italy.stone): the term drops to **36 months**. For a *dirigente*, all 48 months fit within the five-year cap. Omit the payment promise or the geographic limit and the pact is null instead. The rule comes from [`std.law.it.cc.art2125`](../../../std/law/it/cc/art2125.stone).
- [California, §16600](california.stone): **the restraint is void**, even with payment and narrow limits. The rule comes from [`std.law.us.ca.bpc.s16600`](../../../std/law/us/ca/bpc/s16600.stone).

From `examples/`, ask Stone whether both laws agree on shorter bans:

```bash
stone check contracts/noncompete
stone test contracts/noncompete/tests.stone
```

```text
expected check-failed in `california_voids_only_bans_art_2125_voids` (contracts/noncompete/tests.stone:34): A paid, limited ban can pass art. 2125 unchanged and still be void in California.
  witness: months = 1, compensation_agreed = True, area_limited = True
proved: shortening_cannot_cure_missing_compensation
9 queries: 8 proved, 1 failed, 0 unknown; 1 expected, 0 unexpected
```

Even **one month** separates the two outcomes. Art. 2125 does not decide whether the agreed compensation is adequate or what the ban actually covers; those are questions for a court.
