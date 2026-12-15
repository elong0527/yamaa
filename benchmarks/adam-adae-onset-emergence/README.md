# Treatment Emergence Timing

**Goal:** one row per adverse event (AE), marking treatment
emergence (`TRTEMFL`) and the subject's earliest treatment-emergent
event (`AOCCFL`) from onset, first exposure, and the study's
post-last-exposure emergence window: 30 days for a non-serious event,
90 days for a serious one.

**Input:** adverse event records carrying the reported term
(`AETERM`), whether the event was serious (`AESER`, `Y` or `N`, empty
when not recorded) and the collected onset (`AESTDTC`, a date and
time to the minute or to the second, empty when never collected),
plus, from the subject-level analysis dataset (ADSL), the moments of
first and last exposure (`TRTSDTM`, `TRTEDTM`) and the
end-of-treatment status (`EOTSTT`: `COMPLETED`, `DISCONTINUED` or
`ONGOING`). While treatment is ongoing, `TRTEDTM` holds the last
exposure so far. An untreated subject appears in ADSL with an empty
`TRTSDTM` and none of their events get flagged.

**Variables:**

- `ASTDTM` is the onset as a date and time to the second. An onset
  collected only to the minute is read at the start of that minute,
  its seconds taken as `00`, the earliest moment it allows, as a
  start time is completed to its earliest value; no time imputation
  flag is kept. It is empty when no onset was collected.
- `TEENDDTM` is the end of the treatment-emergent window: 30 days
  after last exposure for an event recorded as non-serious, and 90
  days after for any other event, serious or with its seriousness
  not recorded. It stays empty while treatment is ongoing, because
  the window has no end yet, and for an untreated subject.
- `TRTEMFL` holds `Y` when the event started inside the window --
  at or after first exposure and at or before the window end, or at
  any time after first exposure while treatment is ongoing. It stays
  empty for an earlier or later event. A missing onset cannot be
  ruled pre-treatment, so the conservative convention flags it `Y`
  whenever the subject was treated; an untreated subject's events
  stay empty.
- `AOCCFL` holds `Y` on the subject's earliest treatment-emergent
  event, ordered by onset moment with the lower sequence number
  (`AESEQ`) settling ties at the same second. A treatment-emergent
  event with a missing onset cannot be placed in time, so it comes
  after every dated one and carries the flag only when the subject
  has no dated treatment-emergent event. Every subject with a
  treatment-emergent event therefore has exactly one flagged row, and
  a count of subjects read from the flag misses no one. All other
  rows stay empty.

**Note:** emergence is decided at the moment, not the day: an
event that started earlier on the day of first exposure and one
that started later that same day fall on opposite sides, and a
start date alone cannot tell them apart. Both window ends belong to
the window, and a day is 24 hours, so a serious event one second
past 90 days after last exposure is outside it. An onset read at the
start of its minute counts from that moment for both the window and
the order: one collected in the minute a window ends is inside it,
and two collected in the same minute tie, so the lower sequence
number comes first.
