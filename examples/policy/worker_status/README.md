# California's ABC test

A bakery hires a decorator for its custom cakes. Assume the decorator works free of the bakery's control, both by contract and in practice (A), and runs an independent cake decorating business (C). The bakery still fails **B**: decorating cakes is part of its usual business.

The [California Labor Commissioner's FAQ](https://www.dir.ca.gov/dlse/faq_independentcontractor.htm) contrasts the decorator with a plumber fixing a shop's leak. *Dynamex* established the ABC test for wage orders. AB 5 extended it, and AB 2257 put it in Labor Code §2775.

Run from `examples/`:

```sh
../target/debug/stone check policy/worker_status
../target/debug/stone test policy/worker_status/tests.stone
```

Stone finds one expected counterexample to `a_and_c_without_b_make_a_contractor`: A and C hold but `outside_usual_course=False`. An intake check of A and C alone misclassifies an employee.

The example covers one exception. Under §2783(c), a lawyer with an active California license who performs legal work needs a separate *Borello* review. The license alone changes nothing when the lawyer decorates cakes.
