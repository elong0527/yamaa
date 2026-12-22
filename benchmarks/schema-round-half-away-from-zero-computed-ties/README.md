# Round computed ties half away from zero

**Goal:** build `BMIBL` and `WEIGHTCH` by rounding values computed from
collected ones, with a result that is a halfway mark on paper moving away
from zero.

**Input:** one `spec.yaml` over subject-level records with a baseline height
and the weight at baseline and at the end of treatment.

**Variables:**

- `HEIGHTBL`, `WEIGHTBL`, `WEIGHTEN`: the height in centimetres and the two
  weights in kilograms, as collected.
- `BMIBL`: the baseline weight divided by the square of the height in
  metres, rounded to one decimal place; empty when either is missing.
- `WEIGHTCH`: the weight at the end of treatment minus the baseline weight,
  rounded to one decimal place; empty when either is missing.

**Note:** a computer holds most decimals approximately, so a result that is
exactly halfway on paper, such as a body mass index of 36.25, can be
computed as a value a hair below the mark. It is still a tie: the rounded
value is the one a reader gets by working the collected numbers by hand,
where a tool that rounds the computed value as it stands gives the lower one.
