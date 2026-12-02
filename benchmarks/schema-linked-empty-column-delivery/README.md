# Derive What a Partial Delivery Supports, Unchanged When the Rest Arrives

**Goal:** derive each vital-signs record's analysis date (`ADT`), the
subject's first treatment date (`TRTSDT`) and the analysis day (`ADY`) in
ADVS, while the first-exposure dates in the demographics (DM) are still being
collected.

**Input:** two spec files, run in order:

- `spec_adsl.yaml` builds ADSL from DM and saves it as `adsl.csv`. DM carries
  the first-exposure date field (`RFXSTDTC`) for every subject, holding no
  value for a subject whose date has not been collected yet;
- `spec_advs.yaml` is the entry: it reads the vital-signs records and takes
  `TRTSDT` from the saved `adsl.csv`.

**Variables:**

- `VSSEQ` is the vital-signs record's sequence number, which identifies the
  record within its subject;
- `ADT` is the vital-signs date, derived for every record whatever DM holds;
- `TRTSDT` is DM's first-exposure date, taken from ADSL; it stays empty while
  that date has not been delivered;
- `ADY` is the study day of `ADT` from `TRTSDT`: the first treatment day is
  day 1, the day before it is day -1, and there is no day zero; it stays
  empty while `TRTSDT` is.

**Note:** subject 101-001's date has been delivered and subject 101-002's
has not. Both subjects' records are derived, and only the values that need
the missing date stay empty. When the date arrives in a later delivery, the
same two specs derive it with no change. A delivery that leaves the field
out altogether is not accepted: the spec names a field the file does not
have, and the run stops before deriving anything.
