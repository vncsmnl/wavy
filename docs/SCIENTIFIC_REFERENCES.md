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
| Goal ÷ waking hours reaches the limit, on the shortest kind of day with reminders | 700 ml/h → the goal is refused |
| Progress shown | Stops at 100%; the real sum stays in history |
| Goal met | No more reminders that day |
| Late in the day | Never shortens the interval to catch up |
| Messages | Never name an amount to drink |

700 ml/h is the lower end of EFSA's excretion range and below the 778 ml/h measured by Noakes. **It is not a certified safe intake.** The diary is incomplete, and risk exists below it.

## What peer review covers

Peer review and expert panels examined the cited studies and reference values. **Nobody has clinically reviewed Wavy.** These choices are ours: the 700 ml silence rule, the 20% deduction, the cup sizes, the screening list and what each answer does. Where evidence was unclear, the rule chosen is to show no number and send no reminder.

The README and Settings must say: "Wavy gives a general estimate based on published references. It was not reviewed by a health professional and does not replace one." A review is welcome as an open source contribution.

Text used when a rule acts: "Check your entries and follow your own guidance. Don't try to catch up."

## Breaks for eyes, stretching and movement

Sources read on 2026-12-30. These reminders are optional comfort prompts. Statements are marked as above.

**Every number in this section is a design choice (product rule). No study supports an ideal interval.** The World Health Organization says so for sitting, and a controlled trial (S1) found no effect of 20-second breaks.

### Defaults

| Reminder | Default | State |
|---|---:|---|
| Eyes | 30 min | Off until chosen |
| Stretching | 45 min | Off until chosen |
| Movement | 60 min | Off until chosen |

The allowed intervals are 20, 30, 45, 60, 90 and 120 minutes. **Product rule.** The defaults are longer than some schedules that were studied, to keep prompts few. They must not be presented as doses that produce the results of any study below.

### Quiet rules

All are **product rules** with no clinical validation.

| Rule | Value |
|---|---|
| Time between any two notifications | At least 10 min |
| Notifications per hour, water included | At most 2, plus a water reminder the person snoozed |
| Delivery, water included | Waits for a gap in typing, for at most 5 min |
| Two unanswered reminders in a row | At least 2 hours between breaks until one is answered or the day ends |
| Time away from the computer | Counts as a break. A water reminder waits for the return |
| Movement stands in for eyes | Only when its text also says to look far away |

No source here establishes a minimum spacing, an hourly limit, the two-hour rule or what time away is worth. Substituting one break for another was not tested by any of them. S11 gives limited support: in data-entry workers, extra breaks lowered both discomfort and eyestrain.

**Fact.** Waiting for a transition in a task has some support. In S9, 16 people working on programming or diagrams were less frustrated overall when notifications waited for a breakpoint than when they arrived at once (mean wait 89 seconds). The benefit depended on the kind of breakpoint. Against immediate delivery, only medium breakpoints were reported as significantly better, and only for diagrams (2.6 against 4.5 on a 7-point scale). Fine breakpoints, the smallest ones, scored 5.5, numerically worse than immediate delivery. Users wanted notifications unrelated to their task only at coarse breakpoints, between larger activities. Break reminders are of that kind.

**Assumption.** A short pause in typing is our rough stand-in for a transition, and it may resemble a fine breakpoint more than a coarse one. S9 detected breakpoints from application events, not typing gaps. It supports waiting for a real transition between tasks. **It does not show that a short typing pause helps.**

**Fact.** Interruptions have a cost: in S10 they raised reported stress and frustration. Prompts may also lose effect: in S12, activity suggestions worked less over 6 weeks.

### What the evidence says

**Eyes.** **Fact.** In S1, 20-second breaks every 5, 10 or 20 minutes did not change symptoms, reading speed or accuracy during a 40-minute task. In S2, two weeks of 20-20-20 reminders went with fewer symptoms, but there was no control group and computer time also fell. In S3, breaks every 10 minutes or at will lowered some symptoms; no benefit is reported for the single break at 20 minutes. The evidence is mixed and short term.

**Stretching.** None of these sources tested a stretching reminder like this one, and Wavy claims no effect for it. It replaced a reminder to change position; what was read for that follows. **Fact.** S4 found no consensus that particular spinal postures cause low back pain. In S5, high-risk office workers prompted to take breaks, or moved by an inflating seat pad, had less new neck and back pain over 6 months. The pad shifted them automatically, 20 to 60 times an hour, so this does not show that a posture reminder works. For extra breaks and discomfort, S6 rates the evidence very low certainty. There is no support here for one correct posture or for a posture interval.

**Movement.** **Fact.** WHO (S7) recommends limiting sedentary time and states: "There is insufficient evidence to make recommendations on the frequency and/or duration of breaks in sedentary behaviour." In a trial of 11 adults (S8a), only 5 minutes of light walking every 30 minutes lowered glucose over one day. All four schedules tested, including 1 minute every 60 minutes, lowered systolic blood pressure. A meta-analysis of short-term trials (S8b) favoured interruptions every 30 minutes or less for glucose, with low-quality evidence, and found no difference in blood pressure between frequencies. Wavy's 60-minute default claims none of these effects.

### Words the app must not use

This applies to every language, to reminders, settings and the README.

- "prevents", "protects", "treats", "relieves", "cures" or "heals"
- "correct posture", "good posture" or "sit up straight"
- "proven", "optimal", "ideal" or "recommended interval"
- "WHO says every N minutes" or "doctors recommend"
- Promises about eyes, pain, glucose, blood pressure, lifespan, mood or productivity
- An instruction that assumes the person can stand or walk, such as "stand up" or "take a walk"

### Neutral wording

Movement and stretching reminders invite a change without naming a body part the person must use, a position they must reach or how far to go, for example "Move in whatever way works for you" or "Only as far as it feels nice".

**Fact.** S7 says people living with disability can avoid sedentary behaviour while sitting or lying, for example through upper-body activity, and that wheelchair users may unavoidably sit for long periods. It tells women with complications of pregnancy or delivery to seek clinical guidance. **Product rule.** The same neutral text goes to everyone, so Wavy does not have to ask about disability, injury or pregnancy. No source here covers injuries.

### Sources

| Id | Source | Read | Limits |
|---|---|---|---|
| S1 | Johnson & Rosenfield 2023, Optom Vis Sci 100:52-56. [10.1097/OPX.0000000000001971](https://doi.org/10.1097/OPX.0000000000001971), PMID 36473088 | Abstract | 30 young people, one 40-minute task |
| S2 | Talens-Estarelles et al. 2023, Cont Lens Anterior Eye 46:101744. [10.1016/j.clae.2022.101744](https://doi.org/10.1016/j.clae.2022.101744), PMID 35963776 | Abstract | 29 people with symptoms, no control group; gains gone a week after stopping |
| S3 | Redondo et al. 2025, Exp Eye Res 258:110463. [10.1016/j.exer.2025.110463](https://doi.org/10.1016/j.exer.2025.110463), PMID 40466853 | Abstract | 24 young people, 40 minutes; break length not in the abstract |
| S4 | Swain et al. 2020, J Biomech 102:109312. [10.1016/j.jbiomech.2019.08.006](https://doi.org/10.1016/j.jbiomech.2019.08.006), PMID 31451200 | Abstract | Umbrella review to 2018, low back only; associations were also reported |
| S5 | Waongenngarm et al. 2021, Scand J Work Environ Health 47:306-317. [10.5271/sjweh.3949](https://doi.org/10.5271/sjweh.3949), PMID 33906239 | Abstract, plus parts of the full text | 193 high-risk workers; individual schedules; compliance not assessed; no less pain in those who had it |
| S6 | Luger et al. 2025, Cochrane Database Syst Rev 10:CD012886. [10.1002/14651858.CD012886.pub3](https://doi.org/10.1002/14651858.CD012886.pub3), PMID 41060296 | Abstract | 9 trials, 626 workers, very low certainty; break duration not studied |
| S7 | WHO 2020, [Guidelines on physical activity and sedentary behaviour](https://iris.who.int/server/api/core/bitstreams/faa83413-d89e-4be9-bb01-b24671aef7ca/content), ISBN 9789240015128 | Relevant parts of the full text | Population guidance; disability advice partly extrapolated |
| S8a | Duran et al. 2023, Med Sci Sports Exerc 55:847-855. [10.1249/MSS.0000000000003109](https://doi.org/10.1249/MSS.0000000000003109), PMID 36728338 | Abstract | 11 middle-aged and older adults, acute effects only |
| S8b | Yin et al. 2024, Scand J Med Sci Sports 34:e14769. [10.1111/sms.14769](https://doi.org/10.1111/sms.14769), PMID 39630056 | Abstract | 13 crossover trials, 211 people, acute effects, low quality |
| S9 | Iqbal & Bailey 2008, CHI, 93-102. [10.1145/1357054.1357070](https://doi.org/10.1145/1357054.1357070) | Full text ([copy](https://interruptions.net/literature/Iqbal-CHI08.pdf)) | 16 users, one 2-hour session; users labelled breakpoint types afterwards; 61 deferred notifications that users did not accept as breakpoints were left out |
| S10 | Mark, Gudith & Klocke 2008, CHI, 107-110. [10.1145/1357054.1357072](https://doi.org/10.1145/1357054.1357072) | Full text ([copy](https://ics.uci.edu/~gmark/chi08-mark.pdf)) | 48 people, mostly students, interrupted every 2 minutes with questions |
| S11 | Galinsky et al. 2007, Am J Ind Med 50:519-527. [10.1002/ajim.20472](https://doi.org/10.1002/ajim.20472), PMID 17514726 | Abstract | 51 data-entry workers; four extra 5-minute breaks a day |
| S12 | Klasnja et al. 2019, Ann Behav Med 53:573-582. [10.1093/abm/kay067](https://doi.org/10.1093/abm/kay067), PMID 30192907 | Abstract | 44 adults, phone suggestions to move, not desk breaks |

**Checked how.** Abstracts were retrieved from PubMed. Sources marked "Abstract" need a full-text check before the app quotes them.

**Nobody has clinically reviewed these reminders.** Settings and the README must say that they are optional comfort prompts based on limited evidence, and that they are not medical advice.
