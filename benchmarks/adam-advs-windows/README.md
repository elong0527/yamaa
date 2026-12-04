# Assign Analysis Windows by Study Day

**Goal:** assign each systolic blood pressure (`SYSBP`) record to
its analysis window, adding the analysis visit (`AVISIT`), its
numeric order (`AVISITN`), and `ANL01FL`; add an expected record
(`DTYPE` `PHANTOM`) for each planned visit whose window holds no
measurement, and number every record (`ASEQ`).

**Input:** SDTM vital signs records (`VS`) carrying the test code
(`VSTESTCD`), the collected visit (`VISIT`, `VISITNUM`), the
collection date (`VSDTC`), the study day (`VSDY`), and the numeric
result (`VSSTRESN`); and SDTM subject visits (`SV`) listing every
planned visit of every subject, including planned visits that did
not take place, alongside the unscheduled visits. An unscheduled
visit has a decimal visit number after the visit before it, such as
`2.01` and `2.02` after visit `2`. The vital signs records are sorted
by subject, visit number, and collection date, and `VSSEQ` numbers
them in that order.

**Variables:**

- `ASEQ` numbers each subject's records from 1 by parameter, visit
  number, and sequence number, an expected record after a collected
  record of the same visit number.
- `PARAM` is the parameter label with its unit, `Systolic Blood
  Pressure (mmHg)` for `SYSBP`.
- `VSSEQ` is the sequence number of the source vital signs record;
  an expected record has no source record, so it has none.
- `ADT` is the analysis date, carried from the SDTM collection date
  (`VSDTC`); `ADY` is the analysis relative day, carried from the
  SDTM study day (`VSDY`); `AVAL` is the analysis value, carried from
  the SDTM numeric result (`VSSTRESN`). `PARAMCD` mirrors the SDTM
  test code (`VSTESTCD`).
- `AVISIT` is the analysis visit whose window holds the record's
  study day: `SCREENING` before day 0, `BASELINE` on day 1 (study
  days skip from day -1 to day 1), `WEEK 2` on days 2 through 21,
  `WEEK 4` on days 22 through 42, and `POST-TREATMENT` on day 43
  onward with no upper bound. It is missing when the study day is
  missing, so such a record belongs to no window.
- `AVISITN` is the numeric order of the analysis visit: `-1` for
  `SCREENING`, `0` for `BASELINE`, `2` for `WEEK 2`, `4` for
  `WEEK 4`, and `99` for `POST-TREATMENT`; missing when there is
  no window.
- `DTYPE` is `PHANTOM` on an expected record, telling it apart from
  a collected record that has no date; blank on collected records.
- `ANL01FL` is `Y` on the record that represents its study,
  subject, parameter, and analysis visit: the earliest by study
  day, with the lower sequence number breaking a tie on the same
  day. It is blank on every other record, including any record
  with no study day; an expected record never takes the flag,
  even when it is the only record in its window.

**Note:** windows follow the study day rather than the collected
visit name, so a record the site left unscheduled still belongs
to whichever window its day falls in, and a record on or past
day 43 falls in the open-ended final window. Each window starts
with its first day and ends before the next window's first day,
so day 22 opens Week 4 and day 43 opens post-treatment. A planned
screening, baseline, week 2, or week 4 visit whose window holds no
measured study day still appears as an expected record carrying
the planned visit and window, but no sequence number, date, day, or
value, so summaries see a complete visit spine. Unscheduled visits and
planned visits after week 4 never get one.
