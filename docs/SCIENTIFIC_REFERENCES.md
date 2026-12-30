# Scientific references and goal method

Status: approved on 2026-12-30. Sources read on 2026-12-30. Method id: `efsa2010-v1`.

Each statement is marked **Fact** (in the source), **Assumption** (ours, shown to the user) or **Product rule** (a cautious choice with no clinical validation).

## What the numbers mean

| Term | Meaning |
|---|---|
| Total water | Drinking water + other drinks + moisture in food |
| Water from food | The part that comes from eating |
| Water from drinks | Drinking water + every other drink |
| Pure water | What Wavy's goal and widget track |

## Source used

**Fact.** [EFSA 2010, Dietary Reference Values for water](https://doi.org/10.2903/j.efsa.2010.1459) gives adequate intakes of **total water**: 2.5 L/day for males and 2.0 L/day for females aged 14 and over, older adults included. They apply only to moderate temperature and moderate activity (PAL 1.6).

**Fact.** The same opinion says: "It is normally assumed that the contribution of food to total dietary water intake is 20 to 30%, while 70 to 80% are provided by beverages. This relationship is not fixed". Its adult values were derived assuming that drinks contribute up to 80%.

**Fact.** EFSA puts maximal renal excretion at 0.7–1.0 L/hour and warns that intake above it can cause water intoxication.

**Fact.** [IOM 2005](https://www.nationalacademies.org/read/10925/chapter/6) gives higher total intakes (3.7 L males, 2.7 L females) from US survey medians. An adequate intake is not an individual requirement. Wavy does not use this table; it is listed so nobody mixes the two.

**Fact.** [Noakes et al. 2001](https://pubmed.ncbi.nlm.nih.gov/11732457/) gave 6 healthy resting adults 0.9–1.8 L/h for 3 hours. Peak urine production was **778 ± 39 ml/h**. They retained fluid and blood sodium fell from 144 to 136 mmol/L. The authors suggest a limit near 900 ml/h. The sample is very small.

**Fact.** [Guelinckx et al. 2016](https://pmc.ncbi.nlm.nih.gov/articles/PMC5084017/) measured the food share of total water in national surveys. Adult medians by sex were 24–28% in the UK and 35–38% in France.

**What this means for the 20%.** It matches the assumption behind EFSA's adult values, but it is the low end of what people actually get from food. The suggested goal is therefore nearer the high end. That is why the deduction is visible and editable.

**Checked how.** The Noakes abstract and the Guelinckx full text were read directly. The EFSA quotes come from the full text of the opinion, in a [public copy of the PDF](https://hidratarecorecta.ro/EFSAJournal.pdf), because the publisher's page refused automated access. Compare against the publisher's copy before release.

## Calculation

```text
total     = 2500 (male) or 2000 (female)          Fact
food      = 20% of total                          Assumption, editable
drinks    = 0, 300 or 600 ml                      Assumption, editable
pure goal = total − food − drinks, rounded to the nearest 50 ml
```

"Apart from water, how much do you drink a day?" maps to: almost nothing 0, one or two cups 300 ml, three or more 600 ml. These come from no study. They stand for about 1.5 and 3 cups of 200 ml. The screen shows the deduction and accepts an exact number.

| Case | Total | Food | Drinks | Pure water goal |
|---|---:|---:|---:|---:|
| Male, almost nothing | 2500 | 500 | 0 | **2000** |
| Male, 1–2 cups | 2500 | 500 | 300 | **1700** |
| Female, almost nothing | 2000 | 400 | 0 | **1600** |
| Female, 3+ cups | 2000 | 400 | 600 | **1000** |

The user confirms the number or types another. Nothing is applied silently, and logging a coffee never changes the goal.

**Weight and height do not change it.** The adult table does not use them, and a "ml per kg" formula would be invented precision. Both fields are optional and the interface says so.

**Activity and heat do not adjust it.** The source does not support a number for that. Onboarding asks one question: "Strong heat or intense exercise in your routine?" **No** confirms the moderate conditions the table needs. **Yes** means the table does not apply, so Wavy asks for a manual goal. Settings can record activity and heat separately.

## Profile states

Checked in this order:

1. Any screening answer "yes", or a known age under 18 → **blocked**. No estimate, no reminders. Passive diary.
2. Screening "not sure" → **insufficient**, passive until clarified.
3. Screening "none of these", but age or sex skipped, or strong heat or intense exercise → **insufficient**. No estimate. A manual goal with reminders is allowed.
4. Everything needed is present → **complete** if weight and height were given, otherwise **partial**. Both give the same estimate.
5. Result of 0 or less → no suggestion. Ask the user to review.

"None of these" also states that the person is 18 or older, because "I am under 18" is on that list. That is why skipping the age field does not turn reminders off. Aged 65 or more: same table, plus a line suggesting they confirm with a professional.

## Health protection

The screening asks about kidney or heart disease, fluid restriction, pregnancy or breastfeeding, a medicine or condition that changes fluid needs, and age under 18. [Mayo Clinic](https://www.mayoclinic.org/diseases-conditions/hyponatremia/symptoms-causes/syc-20373711) lists several of these as hyponatremia risk factors.

- Wavy stores only yes, no or unsure. It never stores which condition.
- A blocked or unsure user can record a number from their professional, during onboarding or later. It appears as plain text under Goal and profile: no fill, percentage, streak or reminder. A fluid **limit** must never become a target.
- Changing the answer to yes or unsure cancels pending reminders at once.

## Protection against excess (product rules)

| Rule | Value |
|---|---|
| All drinks logged in the last 60 min reach the limit | 700 ml → silence until below it |
| Goal ÷ waking hours reaches the limit | 700 ml/h → reminders cannot be enabled |
| Progress shown | Stops at 100%; the real sum stays in history |
| Goal met | No more reminders that day |
| Late in the day | Never shortens the interval to catch up |
| Messages | Never name an amount to drink |

700 ml/h is the lower end of EFSA's excretion range and below the 778 ml/h measured by Noakes. **It is not a certified safe intake.** The diary is incomplete, and risk exists below it.

## What peer review covers

Peer review and expert panels examined the cited studies and reference values. **Nobody has clinically reviewed Wavy.** These choices are ours: the 700 ml silence rule, the 20% deduction, the cup sizes, the screening list and what each answer does. Where evidence was unclear, the rule chosen is to show no number and send no reminder.

The README and Settings must say: "Wavy gives a general estimate based on published references. It was not reviewed by a health professional and does not replace one." A review is welcome as an open source contribution.

Text used when a rule acts: "Check your entries and follow your own guidance. Don't try to catch up."
