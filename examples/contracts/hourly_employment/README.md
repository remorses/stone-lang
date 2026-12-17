# Hourly employment agreement: reusing `std.law` directly

A California non-exempt hourly employment [agreement](agreement.stone) and handbook that selects the statutes relevant to its clauses and imports reusable calculations and rules from `std.law`:

- **Minimum wage floor:** `std.law.us.usc.t29.s206` (`standard_rate`) and `std.law.us.ca.lab.s515` (`minimum_wage`, `ca_wage_year_in_scope`).
- **FLSA weekly overtime:** `std.law.us.usc.t29.s207` (`Workweek`, `overtime_hours`, `nonexempt_wages_due`) without fabricating dummy `Employee` or `WhiteCollar` records.
- **FMLA unpaid leave:** `std.law.us.usc.t29.s2611` (`Employer`, `Worker`, `eligible`), `std.law.us.usc.t29.s2612` (`Request`, `plausible`, `weeks_available`) and `std.law.us.cfr.t29.p825` (`realistic_service`).
- **Final pay and vacation:** `std.law.us.ca.lab.s201` (`Leaving`, `final_wages_due`, `waiting_time_penalty`) and `std.law.us.ca.lab.s227_3` (`vacation_payout`).

Run the concrete [tests](tests.stone) and Z3 checks:

```bash
cd examples
stone test contracts/hourly_employment/tests.stone
stone check contracts/hourly_employment
```

```text
expected check-failed in `draft_matches_statute` (contracts/hourly_employment/agreement.stone:101): Shift §2 omits nondiscretionary bonuses from the regular rate (29 USC §207(e)) and can fall below California's minimum wage (Lab. Code §1182.12).
  witness: w = Workweek(starts=2027-11-01, hours=41, hourly_rate=$0, bonus=$713.41)
proved: weekly_pay_meets_statute
proved: eligible_worker_gets_at_least_fmla
proved: handbook_floor_always_preserved
33 queries: 32 proved, 1 failed, 0 unknown; 1 expected, 0 unexpected
```

Scope: adult private-sector non-exempt worker in California, 2025-2027, using federal FLSA weekly overtime floored at California's statewide minimum wage (29 USC §218(a)). California daily and seventh-day overtime (Lab. Code §510), meal/rest premiums and local minimum wages are outside this example.
