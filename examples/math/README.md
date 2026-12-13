# Two Lean proofs in Stone

Stone checks the IMO 2000 inequality without an input bound. It checks the sum-of-squares lemma only for `0 <= n <= 7`. Lean proves the original lemma for every natural number.

## IMO 2000, problem 2

For positive `a`, `b`, and `c` with `abc = 1`, the product `(a − 1 + 1/b)(b − 1 + 1/c)(c − 1 + 1/a)` is at most 1.

The [Compfiles Lean source](https://github.com/dwrensha/compfiles/blob/03f9525a489c95e730bbe22a85f0ae08bc595fc0/Compfiles/Imo2000P2.lean#L29-L84) uses 51 lines across the four declarations, including statements and blank lines inside declarations. The main declaration takes 14 of those lines. The proof writes `a = x/y`, `b = y/z`, and `c = z/x` and clears the positive denominators. Schur's inequality gives the resulting cubic bound. Its proof splits on the order of the variables and uses `nlinarith` for the sign of a product.

<details>
<summary>Lean statement and proof, including the three lemmas</summary>

Copyright (c) 2024 David Renshaw. All rights reserved. Released under the [Apache 2.0 license in Compfiles](https://github.com/dwrensha/compfiles/blob/03f9525a489c95e730bbe22a85f0ae08bc595fc0/LICENSE). `problem` is Compfiles' declaration command.

```lean
lemma schur (a b c : ℝ) (ha : 0 ≤ a) (hb : 0 ≤ b) (hc : 0 ≤ c) :
    a^2 * b + a^2 * c + b^2 * a + b^2 * c + c^2 * a + c^2 * b ≤
    a^3 + b^3 + c^3 + 3 * a * b * c := by
  wlog Hcb : c ≤ b with h1
  · have h3 : b ≤ c := le_of_not_ge Hcb
    linarith [h1 a c b ha hc hb h3]
  wlog Hba : b ≤ a with h2
  · have h4 : a ≤ b := le_of_not_ge Hba
    obtain hca | hac : c ≤ a ∨ a ≤ c := le_total c a
    · have := h2 b a c hb ha hc hca h4
      linarith only [this]
    · have := h2 b c a hb hc ha hac Hcb
      linarith only [this]
  have h5 : a * (a - b) * (a - c) + b * (b - a) * (b - c) =
            (a - b) * (a * (a - c) - b * (b - c)) := by ring

  have h6 : 0 ≤ (a - b) * (a * (a - c) - b * (b - c)) := by
    apply mul_nonneg
    · exact sub_nonneg_of_le Hba
    · nlinarith

  rw [← h5] at h6
  have h12 : 0 ≤ (c - a) * (c - b) := by nlinarith only [Hba, Hcb]
  have h13 : 0 ≤ c * (c - a) * (c - b) := by nlinarith only [hc, h12]
  linarith

lemma lemma1 (x y z : ℝ) (hx : 0 < x) (hy : 0 < y) (hz : 0 < z) :
    (-x + y + z) * (x - y + z) * (x + y - z) ≤ x * y * z := by
  linarith [schur x y z (le_of_lt hx) (le_of_lt hy) (le_of_lt hz)]

lemma lemma2 (a b c : ℝ) (ha : 0 < a) (hb : 0 < b)
    (habc : a * b * c = 1) :
    ∃ x y z : ℝ, 0 < x ∧ 0 < y ∧ 0 < z ∧
                 a = x / y ∧ b = y / z ∧ c = z / x := by
  refine ⟨a, 1, (1/b), ha, zero_lt_one, ?_, ?_, ?_, ?_⟩
  · exact one_div_pos.mpr hb
  · exact (div_one a).symm
  · exact (one_div_one_div b).symm
  · field_simp; linarith

problem imo2000_p2 (a b c : ℝ) (ha : 0 < a) (hb : 0 < b) (hc : 0 < c)
    (habc : a * b * c = 1) :
    (a - 1 + 1 / b) * (b - 1 + 1 / c) * (c - 1 + 1 / a) ≤ 1 := by
  -- we follow the solution from
  -- https://web.evanchen.cc/exams/IMO-2000-notes.pdf

  -- Let a = x/y, b = y/z, c = z/x for x, y, z > 0.
  obtain ⟨x,y,z, hx, hy, hz, rfl, rfl, rfl⟩ := lemma2 a b c ha hb habc
  have h1 := lemma1 x y z hx hy hz
  have h2 : 0 < y * z * x := by positivity
  suffices H : (x - y + z) * (y - z + x) * (z - x + y) ≤ (y * z * x) by
    field_simp
    grind
  linarith
```

</details>

[`imo2000-p2.stone`](imo2000-p2.stone) uses 10 nonblank lines for the helper and check. Z3 decides the inequality directly, so the Stone version has no Schur lemma or order cases.

```python
def lhs(a: Number, b: Number, c: Number) -> Number:
    assume a > 0 and b > 0 and c > 0
    return (a - 1 + 1 / b) * (b - 1 + 1 / c) * (c - 1 + 1 / a)


@check
def imo2000_p2(a: Number, b: Number, c: Number):
    assume a > 0          # Lean ha
    assume b > 0          # Lean hb
    assume c > 0          # Lean hc
    assume a * b * c == 1 # Lean habc
    assert lhs(a, b, c) <= 1  # Lean conclusion
```

Dropping `habc` makes the check fail. The checker shows one witness (`a = 128/79, b = 1, c = 3` with Z3 5.4.1); a simpler one is `(3, 2, 3)`, where the left side is `70/9`, greater than 1. For the equality example, fix `c = 1`, so `a = 1/b`. Stone checks that the gap to 1 is `(b - 1) ** 2`. Minimizing `abs(b - 1)` gives `b = 1` and therefore `(1, 1, 1)`. This uses a piecewise linear objective. Direct nonlinear optimization of the product on a positive bounded slice returned `unknown`.

## Sum of squares by induction

The [Compfiles lemma from Hungary 1998, problem 6](https://github.com/dwrensha/compfiles/blob/03f9525a489c95e730bbe22a85f0ae08bc595fc0/Compfiles/Hungary1998P6.lean#L30-L36) proves the sum formula in seven lines, including its statement. Copyright (c) 2023 David Renshaw. All rights reserved. Released under the same Apache 2.0 license.

```lean
lemma sum_range_square_mul_six (n : ℕ) :
    (∑i ∈ Finset.range n, (i + 1)^2) * 6 = n * (n + 1) * (2 * n + 1) := by
  induction n with
  | zero => rfl
  | succ n ih =>
    rw [Finset.sum_range_succ, add_mul, ih]
    ring
```

[`sum-of-squares.stone`](sum-of-squares.stone) uses 10 nonblank lines for the recursive sum and bounded check. Stone uses `Int` with `n >= 0` for Lean's `ℕ`. The sum takes `n + 1` calls, including the base case, so eight calls cover `0 <= n <= 7`. Remove the upper bound and the checker reports `unknown`. A concrete `stone run` at `n = 8` still returns 204.

```python
def sum_squares(n: Int) -> Int:
    assume n >= 0  # Lean n : ℕ
    if n == 0:
        return 0
    return sum_squares(n - 1) + n ** 2  # Lean Finset.sum_range_succ


@check
def sum_range_square_mul_six_bounded(n: Int):
    assume n >= 0  # Lean n : ℕ
    assume n <= 7  # Stone needs n + 1 calls, including the base case.
    assert sum_squares(n) * 6 == n * (n + 1) * (2 * n + 1)  # Lean conclusion
```

## Checker output

Run from `examples/` after `cargo build`. The failing check and the unknown are deliberate, so each has an `@expect` with its reason, and the command exits with status 0.

```text
$ ../target/debug/stone check math/imo2000-p2.stone math/sum-of-squares.stone
expected check-failed in `without_abc_eq_one` (math/imo2000-p2.stone:21): Without abc = 1 the inequality is false, for example at (3, 2, 3) the left side is 70/9: a deliberate check that the assumption is needed.
  witness: a = 128/79, b = 1, c = 3
expected unknown in `sum_range_square_mul_six_unbounded` (math/sum-of-squares.stone:17): Induction is out of reach: the recursion is unrolled 8 times, so the checker cannot decide the lemma for every n.
  unknown: a witness may need recursion deeper than 8 calls
proved: imo2000_p2
proved: gap_on_c_one
proved: sum_range_square_mul_six_bounded
explore math.imo2000-p2.distance_to_equality_on_c_one minimum: explored: 0 (witness: b = 1)
explore math.imo2000-p2.distance_to_equality_on_c_one maximum: explored: unbounded
17 queries: 13 proved, 1 failed, 1 unknown, 2 explored; 2 expected, 0 unexpected
```

With Z3 4.14.0, three separate runs per file took 0.05 s each for the inequality and 0.07 to 0.08 s for the sum, measured with `/usr/bin/time -p`. These are Stone CLI timings, not a comparison with Lean.

To replay the counterexample or evaluate the sum beyond the checker bound:

```sh
../target/debug/stone run math/imo2000-p2.stone lhs --input math/imo2000-p2.witness.json
../target/debug/stone run math/sum-of-squares.stone sum_squares --input math/sum-of-squares.eight.json
```

## What `proved` means

Stone asks Z3 if any input satisfies the assumptions and violates the assertion. For the inequality, Stone encodes exact rational `Number` values as SMT reals. Z3 decides the resulting nonlinear real arithmetic query. No violating real tuple exists in the encoding, so no rational tuple violates it either. `stone run` uses exact rationals, not floating point.

Stone trusts its compiler's encoding and Z3's answer. It emits no proof certificate. Lean's kernel checks the proof term produced by the tactics. Stone has no proof terms, no induction, no modulo operator, and no general quantifiers in user code. `all` and `any` range over lists, and the checker models up to three items per symbolic list input by default.
