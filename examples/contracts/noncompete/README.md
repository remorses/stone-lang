# One noncompete, two laws

> In return for the agreed payment, the employee will not sell competing payroll software in the city where they worked for 48 months after leaving.

Assume a written agreement, an ordinary employee and no sale of a business. [The same clause](clause.stone) gets two different answers:

- [Italy, art. 2125](../../../library/codex/it/cc/art2125.stone): the term drops to **36 months**. For a *dirigente*, all 48 months fit within the five-year cap. Omit the payment promise or the geographic limit and the pact is null instead.
- [California, §16600](../../../library/codex/us/ca/bpc/s16600.stone): **the restraint is void**, even with payment and narrow limits.

From `examples/`, ask Stone whether both laws agree on shorter bans:

```bash
stone check contracts/noncompete
stone test contracts/noncompete/tests.stone
```

```text
  witness: months = 1, compensation_agreed = True, area_limited = True
```

Even **one month** separates the two outcomes. Passing the Italian checks does not prove enforceability. A reviewer still needs to assess the compensation and the actual scope of the ban.
