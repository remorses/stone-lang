# Italian codes findings

Of 25 original Stone findings, **9 confirmed, 1 corrected, 15 withdrawn**. The nine confirmed findings are stale citations in the text checked on 14 December 2026. A failed lookup does not prove that a court has no applicable rule. The correction concerns the share charged for the surviving spouse’s rights under art. 540.

```sh
stone check \
  std/law/it/cc/art540.stone \
  std/law/it/cc/art2625.stone \
  std/law/it/cc/art2409_octiesdecies.stone \
  std/law/it/cc/tests.stone \
  std/law/it/cp/art81.stone \
  std/law/it/cp/art649.stone \
  std/law/it/cp/art646.stone \
  std/law/it/cp/art573.stone \
  std/law/it/cp/art517ter.stone \
  std/law/it/cp/art131bis.stone \
  std/law/it/cp/tests.stone \
  std/law/it/cds/art186.stone \
  std/law/it/cds/art203.stone \
  std/law/it/cds/tests.stone \
  std/law/it/l689_1981/art14.stone \
  std/law/it/l689_1981/tests.stone \
  std/law/it/l241_1990/art20.stone \
  std/law/it/l241_1990/tests.stone
# 229 queries: 219 proved, 10 failed, 0 unknown; 10 expected, 0 unexpected

stone test std/law/it/cc/*.stone std/law/it/cp/*.stone std/law/it/cds/*.stone \
  std/law/it/l241_1990/*.stone std/law/it/l689_1981/*.stone
# 46 passed, 0 failed
```

## Codice penale art. 649: pending dissolution is a specific exception

**Withdrawn (one conflict).** [D.Lgs. 6/2017 art. 1 c. 1 lett. c–d](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:2017-01-19;6~art1!vig=2026-12-14) added both provisions together. [Art. 649](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1930-10-19;1398:1~art649!vig=2026-12-14) generally exempts civil partners, but paragraph 2 addresses the narrower period between notice to the registrar and dissolution. The model gives that clause priority under the [speciality principle](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1930-10-19;1398:1~art15!vig=2026-12-14). A complaint is required in that interval unless paragraph 3 excludes the family regime. This is a statutory reading, not a claim of a ruling on this exact case.

## Codice penale art. 81: the cumulative ceiling controls both examples

**Withdrawn (two failed checks).** [L. 251/2005 art. 5](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:2005-12-05;251~art5!vig=2026-12-14) begins the one-third rule with “Fermi restando i limiti indicati al terzo comma”. The original model ignored that qualification in the lower bound. [Art. 81 c. 3](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1930-10-19;1398:1~art81!vig=2026-12-14) preserves both the [sum of individual sentences](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1930-10-19;1398:1~art73!vig=2026-12-14) and the [30-year cap](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1930-10-19;1398:1~art78!vig=2026-12-14) for the temporary prison terms modeled here.

With repeated recidivism applied, the tests give 42 months for 36 + 6, and 360 months for 288 + 120. Stone proves `continuazione_range_is_nonempty` for the modeled bounds. The model excludes life imprisonment under art. 73 c. 2.

## Codice civile art. 2409-octiesdecies: the replacement clause cites a repealed article

**One stale citation.** [D.Lgs. 47/2026 art. 9](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:2026-03-27;47!vig=2026-12-14~art9) repealed [art. 2386](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1942-03-16;262!vig=2026-12-14:2~art2386) in lett. h) but cited it in lett. ccc). [Art. 11](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:2026-03-27;47!vig=2026-12-14~art11) did not defer either change. From 29 April 2026, [art. 2409-octiesdecies c. 4](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1942-03-16;262!vig=2026-12-14:2~art2409octiesdecies) points to the repealed article if no other director qualifies for the committee.

This does not show that replacement is impossible. Lett. bbb) added [art. 2409-septiesdecies.1](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1942-03-16;262!vig=2026-12-14:2~art2409septiesdecies.1), which specifically covers one-tier boards and requires committee approval for co-option. Stone checks the printed reference, not a judicial correction.

```text
expected repealed-reference in `replace_committee_member` (std/law/it/cc/art2409_octiesdecies.stone:38): D.Lgs. 47/2026 art. 9 lett. ccc) cites art. 2386, repealed by lett. h) on the same date. The new one-tier procedure is in art. 2409-septiesdecies.1.
  witness: qualified_director_available = False, vacancy = BoardVacancy(board_size=4, remaining_shareholder_appointed=3, simul_stabunt_clause=False), today() = 2026-04-29
```

## Codice penale artt. 573–574: two repealed targets still named

**Two textual references, not two available defenses.** [Art. 573](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1930-10-19;1398:1~art573!vig=2026-12-14) and [art. 574](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1930-10-19;1398:1~art574!vig=2026-12-14) both end with “Si applicano le disposizioni degli articoli 525 e 544.” Stone checks each shared target once. [L. 442/1981 art. 1](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:1981-08-05;442~art1!vig=2026-12-14) repealed [art. 544](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1930-10-19;1398:1~art544!vig=2026-12-14) (extinction by marriage). [L. 66/1996 art. 1](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:1996-02-15;66~art1!vig=2026-12-14) repealed the chapter containing [art. 525](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1930-10-19;1398:1~art525!vig=2026-12-14) (mitigation on qualifying return). [Commentary on art. 573](https://www.brocardi.it/codice-penale/libro-secondo/titolo-xi/capo-iv/art573.html) treats the final clause as obsolete.

```text
expected repealed-reference in `extinguished_under_573_c3` (std/law/it/cp/art573.stone:55): Art. 573 c. 3 and art. 574 c. 3 c.p. still state 'Si applicano le disposizioni degli articoli 525 e 544', citing the abolished matrimonio riparatore (art. 544 c.p., repealed on 1981-08-25 by L. 442/1981).
  witness: a = MinorAbduction(age=0, minor_consents=False, purpose=OTHER, offender_married_victim=False, release=Release(before_conviction=False, lewd_act_committed=False, spontaneous=False, taken_home_or_safe_place=False)), today() = 1981-08-25
expected repealed-reference in `mitigated_under_573_c3` (std/law/it/cp/art573.stone:64): Art. 573 c. 3 and art. 574 c. 3 c.p. still cite art. 525 c.p., repealed on 1996-03-06 by L. 66/1996.
  witness: a = MinorAbduction(age=0, minor_consents=False, purpose=OTHER, offender_married_victim=False, release=Release(before_conviction=False, lewd_act_committed=False, spontaneous=False, taken_home_or_safe_place=False)), today() = 1996-03-06
```

**Withdrawn (one gap).** A nonconsenting 14–17-year-old taken for marriage or sexual purposes falls outside these two provisions, assuming no mental infirmity. That does not establish impunity. [Art. 605](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1930-10-19;1398:1~art605!vig=2026-12-14) separately requires deprivation of personal liberty. [Cass. pen. 38438/2001](https://www.brocardi.it/codice-penale/libro-secondo/titolo-xi/capo-iv/art574.html) distinguishes that interest from custody. `abduction_max_months` returns `None` outside its scope.

## Codice civile artt. 2625, 2629-bis, 2635, 2638: four references to repealed TUF art. 116

**Four stale citations.** [L. 21/2024 art. 4 c. 1 lett. d)](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:2024-03-05;21!vig=2026-12-14~art4) repealed [TUF art. 116](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:1998-02-24;58!vig=2026-12-14~art116) on 27 March 2024. Paragraph 3 introduced [art. 2325-ter](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1942-03-16;262!vig=2026-12-14:2~art2325ter), whose share definition starts “Ai fini di cui all'articolo 2325-bis”. The law does not expressly redirect these four citations or preserve art. 116 for them.

[Art. 2625 c. 3](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1942-03-16;262!vig=2026-12-14:2~art2625), [art. 2635 c. 4](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1942-03-16;262!vig=2026-12-14:2~art2635) and [art. 2638 c. 3](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1942-03-16;262!vig=2026-12-14:2~art2638) cite art. 116 for doubling penalties. [Art. 2629-bis](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1942-03-16;262!vig=2026-12-14:2~art2629bis) cites it to identify covered issuers. Stone now requires damage where relevant and skips the citation when listing or supervision independently suffices. The witnesses show a failed lookup, not that anyone qualifies or escapes liability. The tests also exercise issuers that met the former Consob criteria.

```text
expected repealed-reference in `art2625_max_imprisonment_months` (std/law/it/cc/art2625.stone:30): Art. 2625 c. 3 still cites repealed TUF art. 116 for doubling imprisonment when shareholders suffer damage.
  witness: i = Issuer(listed_regulated_market=False, meets_consob_widely_distributed_criteria=False), damage_to_shareholders = True, today() = 2024-03-27
expected repealed-reference in `art2629bis_frame_months` (std/law/it/cc/art2625.stone:49): Art. 2629-bis still cites repealed TUF art. 116 for one route to coverage when nondisclosure causes damage.
  witness: i = Issuer(listed_regulated_market=False, meets_consob_widely_distributed_criteria=False), supervised_entity = False, damage_caused = True, today() = 2024-03-27
expected repealed-reference in `art2635_frame_months` (std/law/it/cc/art2625.stone:60): Art. 2635 c. 4 still cites repealed TUF art. 116 for doubling private bribery penalties.
  witness: i = Issuer(listed_regulated_market=False, meets_consob_widely_distributed_criteria=False), today() = 2024-03-27
expected repealed-reference in `art2638_frame_months` (std/law/it/cc/art2625.stone:73): Art. 2638 c. 3 still cites repealed TUF art. 116 for doubling penalties for obstruction of supervision.
  witness: i = Issuer(listed_regulated_market=False, meets_consob_widely_distributed_criteria=False), today() = 2024-03-27
```

## Codice civile art. 540 c. 2: which share bears the last part of the charge?

**One textual ambiguity, not an overpayment.** [Art. 540 c. 2](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1942-03-16;262!vig=2026-12-14:2~art540) charges habitation and furniture use first to the disposable share, then to the spouse’s reserve and finally to the children’s reserve. With ascendants but no children, [art. 544](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1942-03-16;262!vig=2026-12-14:2~art544) reserves half for the spouse and a quarter for ascendants. The list ends with “ed eventualmente sulla quota riservata ai figli.” It does not name ascendants. On €200,000 with no lifetime gifts, the named shares cover €150,000 of €160,000 in rights. The model records €10,000 as unassigned, not as extra money distributed. It does not decide whether to extend the rule for children to ascendants.

```text
expected check-failed in `named_shares_cover_home_rights` (std/law/it/cc/tests.stone:23): Art. 540 c. 2 names no charge against ascendants. With art. 544 and no children, the named shares cover only three quarters of the estate.
  witness: e = SpouseEstate(net_estate=€0.01, home_rights=€0.01, children=0, ascendants=1, siblings=0)
proved: reserve_accounting_balances
proved: su_4847_2013_balances_when_rights_fit_estate
```

**Two intestacy checks withdrawn.** [Cass. SU 4847/2013 and Cass. 4008/2023](https://www.brocardi.it/codice-civile/libro-secondo/titolo-i/capo-x/sezione-i/art540.html) distinguish division on intestacy from calculating reserves. On intestacy, deduct the rights before dividing the residue under [art. 581](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1942-03-16;262!vig=2026-12-14:2~art581) or [art. 582](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1942-03-16;262!vig=2026-12-14:2~art582). The first discarded check counted the rights twice. The second assumed payment in full despite insufficient assets. This model does not resolve creditor claims. For reserves, use the [art. 556](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1942-03-16;262!vig=2026-12-14:2~art556) base without first deducting those rights.

## Codice penale art. 517-ter: the closure provision it cites was repealed

**One stale reference.** [Art. 517-ter c. 3](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1930-10-19;1398:1~art517ter!vig=2026-12-14) still names “517-bis, secondo comma”. [L. 75/2026 art. 1 c. 1 lett. b](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:2026-04-21;75~art1!vig=2026-12-14) repealed [art. 517-bis](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1930-10-19;1398:1~art517bis!vig=2026-12-14) effective 29 May 2026. Its [former second paragraph](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1930-10-19;1398:1~art517bis!vig=2026-01-01) allowed closure or licence revocation. The new [art. 517-octies](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1930-10-19;1398:1~art517octies!vig=2026-12-14) names only arts. 517-sexies and 517-septies for temporary closure.

```text
expected repealed-reference in `industrial_counterfeiting_accessory_sanction` (std/law/it/cp/art517ter.stone:28): Art. 517-ter c. 3 c.p. still cites the optional closure or licence revocation in art. 517-bis c. 2 c.p., which L. 75/2026 art. 1 c. 1 lett. b repealed on 2026-05-29 without updating art. 517-ter.
  witness: particular_gravity = False, specific_recidivism = False, today() = 2026-05-29
```

The witness tests whether the citation resolves, not whether a court would impose a sanction. It does not settle whether art. 517-ter incorporated the earlier wording.

## L. 241/1990: longer decrees and responses to a proposed refusal

**No established gap.** [Art. 20 c. 1](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:1990-08-07;241!vig=2026-12-14~art20) names art. 2 cc. 2 and 3, not c. 4. But [art. 2 c. 4](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:1990-08-07;241!vig=2026-12-14~art2) calls the longer decrees *i decreti di cui al comma 3*. [L. 69/2009 art. 7](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:2009-06-18;69!vig=2026-12-14~art7) introduced that wording. The old model made these categories disjoint. `art20.stone` now uses the decree's actual term, including 120 days in the test. This is a reading, not a ruling on a specific permit. Check the deadline on the [art. 18-bis receipt](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:1990-08-07;241!vig=2026-12-14~art18bis).

**Express timing rule.** [Art. 10-bis](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:1990-08-07;241!vig=2026-12-14~art10bis), as amended by [D.L. 76/2020 art. 12 c. 1(e)](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legge:2020-07-16;76!vig=2026-12-14~art12), resumes the clock ten days after observations or at the end of the ten-day response period if none arrive. A day-one reply gives 11 rather than 10 days of suspension. Stone proves the difference equals the response time.

## L. 689/1981 art. 14 c. 5: stale citation, same opposition period

**Repealed reference.** For residents abroad whose address is unknown, [art. 14 c. 5](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:1981-11-24;689!vig=2026-12-14~art14) preserves reduced payment until the opposition deadline in [former art. 22 c. 2](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:1981-11-24;689!vig=2011-01-01~art22). [D.Lgs. 150/2011 art. 34 c. 1(a)-(b)](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:2011-09-01;150!vig=2026-12-14~art34) replaced paragraph 1 and repealed paragraphs 2–7. It left art. 14 unchanged.

```text
expected repealed-reference in `literal_reduced_payment_deadline_days` (std/law/it/l689_1981/art14.stone:43): Art. 14 c. 5 still cites art. 22 c. 2, repealed by D.Lgs. 150/2011 art. 34 c. 1(b). Current art. 22 c. 1 points to art. 6 of that decree; c. 6 retains 60 days from notice of the order for residents abroad.
  witness: resides_abroad = True, address_known = False, today() = 2011-10-06
```

The witness dates the **citation failure**, not a loss of rights. [Current art. 22](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:1981-11-24;689!vig=2026-12-14~art22) leads to [art. 6 c. 6](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:2011-09-01;150!vig=2026-12-14~art6). The 60 days run from notice of the order, not discovery of the violation. [Art. 36](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:2011-09-01;150!vig=2026-12-14~art36) preserves the old rules for pending disputes.

**Not a minimum-fine violation.** [Art. 16 c. 1](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:1981-11-24;689!vig=2026-12-14~art16) sets a separate reduced payment, before costs. Stone proves it falls below an express minimum exactly when `max < 3 × min`. The €100–€200 test is hypothetical. Paragraph 2's within-band requirement covers a different amount set by a local authority.

## Codice della strada artt. 186 and 186-bis: night increase, not a contradiction

**Statutory threshold.** [L. 94/2009 art. 3 c. 55](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:2009-07-15;94!vig=2026-12-14~art3) introduced separate night rules. [Art. 195 c. 2-bis](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:1992-04-30;285!vig=2026-12-14~art195) does not list art. 186. [Art. 186 c. 2-sexies](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:1992-04-30;285!vig=2026-12-14~art186) increases the criminal *ammenda* only. For an ordinary driver without an accident or [alcolock enhancement](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:2024-11-25;177!vig=2026-12-14~art1), the nighttime minimum goes from €543 at 0.80 g/l to €800 × 4/3 at 0.81 before sentencing and rounding. Stone now checks the threshold rather than an invented €300 limit.

**Revocation not established.** [Art. 186-bis c. 5](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:1992-04-30;285!vig=2026-12-14~art186bis), introduced by [L. 120/2010 art. 33](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:2010-07-29;120!vig=2026-12-14~art33), says *recidiva nel triennio*. The witness supplied a repeat flag, not a prior reading, adjudication or payment history. Two positive readings alone do not prove legal recidivism. Even the general [administrative repetition rule](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:1981-11-24;689!vig=2026-12-14~art8bis) distinguishes reduced payment and reserves special rules. The model no longer predicts revocation.

## Codice penale art. 131-bis: the legislature changed the threshold

**Withdrawn (one failed check).** [D.Lgs. 150/2022 art. 1 c. 1 lett. c](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:2022-10-10;150~art1!vig=2026-12-14) expressly replaced a five-year maximum with a two-year minimum. Comparing hypothetical offenses by maximum alone tests the wrong criterion. Stone proves `post_cartabia_monotonic_in_minimum` with the other [eligibility conditions](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1930-10-19;1398:1~art131bis!vig=2026-12-14) fixed. Even [before the reform](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1930-10-19;1398:1~art131bis!vig=2022-01-01), [Corte cost. 156/2020](https://www.cortecostituzionale.it/scheda-pronuncia/2020/156) extended eligibility to offenses without an express custodial minimum.

## Codice penale artt. 646 and 649-bis: incapacity is not a standalone trigger

**Withdrawn (one failed check).** [Art. 646](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1930-10-19;1398:1~art646!vig=2026-12-14) requires a complaint by default. [L. 3/2019 art. 1 c. 1 lett. v](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:legge:2019-01-09;3~art1!vig=2026-12-14) added incapacity as a condition, not a new offense category. [D.Lgs. 150/2022 art. 2 c. 1 lett. q](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:2022-10-10;150~art2!vig=2026-12-14) retained that structure. For misappropriation, [art. 649-bis](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1930-10-19;1398:1~art649bis!vig=2026-12-14) first requires necessary deposit or the art. 61 n. 11 aggravator. The tests distinguish simple misappropriation from abuse of trust. [Arts. 120](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1930-10-19;1398:1~art120!vig=2026-12-14) and [121](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:regio.decreto:1930-10-19;1398:1~art121!vig=2026-12-14) provide for representatives or a special curator in specified cases.

## Codice della strada art. 203: alternative routes, different deadlines

**No double appeal.** [Art. 203](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:1992-04-30;285!vig=2026-12-14~art203) cannot be read alone. [Art. 204-bis](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:1992-04-30;285!vig=2026-12-14~art204bis), replaced by [D.Lgs. 150/2011 art. 34 c. 6(a)](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:2011-09-01;150!vig=2026-12-14~art34), says *alternativamente*. The [Prefettura di Milano](https://prefettura.interno.gov.it/it/prefetture/milano/ricorsi) distinguishes challenging the same ticket twice from challenging a later adverse order.

**Nominal periods.** The Prefetto route allows 60 days. [Art. 7 c. 3](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:2011-09-01;150!vig=2026-12-14~art7) allows 30 days in court, or 60 for residents abroad. `art203.stone` checks both filing orders and tests day 45 without calendar adjustments.
