# Hourly employment agreement: clauses and the federal law that overrides them

A California non-exempt hourly [agreement](agreement.stone) and handbook. It holds the clauses only. [`federal.stone`](federal.stone) adds the statute rules with `@amends`, built from `std.law`:

- **Shift §2 overtime:** FLSA weekly overtime and regular rate from `std.law.us.usc.t29.s207` (`Workweek`, `nonexempt_wages_due`), floored by 29 USC §218(a) at the higher of `s206.standard_rate` and the California `s515.minimum_wage`.
- **Handbook §4 leave:** FMLA from `std.law.us.usc.t29.s2611` (`eligible`) and `std.law.us.usc.t29.s2612` (`weeks_available`), counting service under `std.law.us.cfr.t29.p825`.
- **Final pay and vacation:** the agreement has no clause, so `std.law.us.ca.lab.s201` (`final_wages_due`, `waiting_time_penalty`) and `std.law.us.ca.lab.s227_3` (`vacation_payout`) apply directly.

Run the concrete [tests](tests.stone) and Z3 checks:

```bash
cd examples
stone test contracts/hourly_employment/tests.stone
stone check contracts/hourly_employment
```

```text
proved: weekly_pay_never_below_the_flsa_minimum
proved: eligible_worker_gets_at_least_fmla_leave
proved: handbook_leave_never_reduced
22 queries: 22 proved, 0 failed, 0 unknown; 0 expected, 0 unexpected
```

Shift §2 pays the half-time premium on the base rate and leaves the attendance bonus out of the regular rate (29 USC §207(e)). With a $46 bonus over 46 hours, the clause pays $1,026 and the law $1,029; the test asserts `"29 USC §§207(a)(1), (e), 218(a)" in cites(weekly_pay(w))`.

Scope: adult private-sector non-exempt worker in California, 2025-2027. California daily and seventh-day overtime (Lab. Code §510), meal/rest premiums and local minimum wages are outside this example.
