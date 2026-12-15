# Record race and ethnicity, with one supplemental record per race

**Goal:** build one Demographics (DM) record per subject carrying race
(`RACE`) and ethnicity (`ETHNIC`), and one supplemental Demographics
(SUPPDM) record per reported race for each subject who marked several.

**Input:** electronic data capture (EDC) output in long form, one row per
collected item; each race option a subject marks contributes one race row,
and ethnicity contributes its own row. A race marked twice counts once.

**Variables:**

- **RACE** (DM): reported race in controlled terms: `WHITE`, `ASIAN`,
  `BLACK OR AFRICAN AMERICAN`, `AMERICAN INDIAN OR ALASKA NATIVE`,
  `NATIVE HAWAIIAN OR OTHER PACIFIC ISLANDER` (a reported Pacific Islander
  included), `MULTIPLE` when several races were marked, `OTHER` for a
  listed free-text answer that fits none of the named races, `UNKNOWN` for
  a refused answer, and `NOT REPORTED` for a recorded non-answer; blank
  when no race item was marked or a single answer is not in the sponsor's
  list. A refusal or non-answer is not a race: marked beside a race, it is
  left out, so the race marked decides `RACE`.
- **ETHNIC** (DM): reported ethnicity in controlled terms:
  `HISPANIC OR LATINO`, `NOT HISPANIC OR LATINO`, `NOT REPORTED`, or
  `UNKNOWN`; blank when no ethnicity item was collected or its answer is
  not in the sponsor's list.
- **IDVARVAL** (SUPPDM): the subject identifier, linking the record to its
  DM row through `IDVAR` = `USUBJID`.
- **QNAM** / **QLABEL** (SUPPDM): `RACE1` / `Race 1`, `RACE2` / `Race 2`,
  and so on, one per distinct race the subject marked (a refusal or
  non-answer is not one), numbered in alphabetical order of the collected
  answer because the input carries no report order.
- **QVAL** (SUPPDM): that race in controlled terms, as in **RACE**.
- **QORIG** (SUPPDM): the origin, always `CRF`; **QEVAL** is blank.

**Note:** SUPPDM carries race records exactly for the subjects whose DM
record says `MULTIPLE`, however many races they marked.
