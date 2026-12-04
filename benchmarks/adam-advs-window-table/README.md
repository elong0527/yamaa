# Assign Analysis Windows from the Window Table

**Goal:** place each systolic blood pressure (`SYSBP`) measurement
into its analysis window, assigning the visit order number
(`AVISITN`), the window target day (`AWTARGET`), the distance from
target (`AWTDIFF`), the window's first and last days (`AWLO`,
`AWHI`) and their unit (`AWU`), and marking `ANL01FL` on the record
that represents its window.

**Input:** pre-derived measurement records carrying `ADT`
(analysis date), `ADY` (relative study day), and `AVAL` (measured
value) alongside the visit as collected, plus each study's own
window table, shared by all parameters, that gives for each
analysis visit its order number, its first and last study day,
and its target day.

**Variables:**

- `PARAM` is the parameter label with its unit, `Systolic Blood
  Pressure (mmHg)` for `SYSBP`.
- `AVISITN` is the order number of the analysis visit whose
  window holds the record: the one window, matched within the
  same study, whose range from its first through its last study
  day, both ends inclusive, contains the record's study day. It
  is missing when no window contains the day.
- `AWTARGET` is the target day stated by the matched window;
  missing when no window matched.
- `AWTDIFF` is the absolute difference between the record's study
  day and its target day, the same before and after the target;
  missing when there is no window or no study day.
- `AWLO` and `AWHI` are the first and last study days of the
  matched window, and `AWU` is their unit, `DAYS`; all three are
  missing when no window matched.
- `ANL01FL` is `Y` on the record nearest its window target, the
  smallest `AWTDIFF`, among
  records for the same study, subject, parameter, and analysis
  visit, with the lower sequence number breaking a tie; blank on
  every other record, including any record with no window.

**Note:** an assigned window brings its analysis visit (`AVISIT`),
order number, target day, bounds and unit together, so a record with
no window has none of them. A record has no window when it has no study
day, when its day falls in a gap between stated ranges, or when its
day sits on or past the first day of a window whose last day was
never stated: an absent bound is not an open-ended one. Window
edges are inclusive, so study day 21 closes Week 2 and day 22
opens Week 4.
