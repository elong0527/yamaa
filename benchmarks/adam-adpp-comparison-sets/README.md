# Records Each Planned Treatment Comparison Uses

**Goal:** place each pharmacokinetic (PK) parameter record of a
three-period crossover in its period with the treatment actually given
(`APERIOD`, `TRTA`), flag the records each planned test-versus-reference
comparison uses (`ANL01FL`, `ANL02FL`), and carry the planned sequence
(`TRTSEQP`).

**Input:** the SDTM PK parameters (PP), one record per parameter and
profile, with the date and time of the dose the profile follows
(`PPRFTDTC`); the subject-level dataset (ADSL) with the planned sequence
and, for each period, its start and end dates and the treatment actually
given; and a table of the planned comparisons, each with its number
(`COMPNO`), test treatment (`TESTTRT`) and reference treatment
(`REFTRT`).

**Variables:**

- `PARAMCD` is the parameter code (`PPTESTCD`) and `PARAM` its name with
  its unit.
- `APERIOD` is the period whose start and end dates hold the date of the
  dose the profile follows, and `TRTA` the treatment the subject actually
  received in that period.
- `TRTSEQP` is the subject's planned sequence of treatments.
- `AVAL` is the parameter value in standard units (`PPSTRESN`); empty for
  a parameter that could not be calculated.
- `ANL01FL` is `Y` on the records comparison 1 uses and empty on every
  other record; `ANL02FL` does the same for comparison 2. A record is
  used when its treatment is one of the comparison's two treatments,
  its own value is evaluable, and the same subject has an evaluable
  value of the same parameter under the comparison's other treatment.
  Evaluable means present and greater than zero.

**Note:** pairs are judged per parameter, so a subject can be in a
comparison for one parameter and out of it for another, and a value
that is missing or zero also takes its partner record out of that
comparison. A treatment that is the test of one comparison and the
reference of the other can carry both flags. Every record stays in the
dataset.
