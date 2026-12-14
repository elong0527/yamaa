# Protocol Review Flags

**Goal:** one row per adverse event (AE), flagging the infusion
reactions with fever that started while a suspect drug lot was in
use, which the protocol asks the medical monitor to review
(`REVIEWFL`).

**Input:** adverse event records carrying the reported term
(`AETERM`), the sponsor's line identifier (`AESPID`), the collected
start (`AESTDTC`: a date, or a date and time, empty when never
collected), and the highest body temperature recorded during the
event (`MAXTEMP`, in degrees Celsius, from the infusion-reaction
form; empty when not recorded).

**Variables:**

- `ASTDT` is the analysis start date: the date of the collected
  start, whether or not a time was collected with it. It is empty
  when no start was collected.
- `ASTDTM` is the analysis start date and time, filled only when a
  time was collected; a start collected as a date alone gets no
  time.
- `REVIEWFL` is `Y` when the event meets all three review criteria;
  anything else is `N`.

**Note:** a drug lot later found out of specification was infused
from 09:30 on 1 January 2025 until it was withdrawn at the end of
31 January 2025. The protocol asks for medical review of each
infusion reaction with fever that started in that period. The
window is checked to the minute when a time was collected; a start
collected as 1 January alone cannot be placed before or after 09:30,
so it cannot be shown in the window and is `N`, as is an event with
no start. Infusion reactions are recorded on their own log, whose
identifiers begin with the literal text `INF_`; infections are
recorded on another log, whose identifiers begin `INFC_`, and must
not be taken for infusion reactions. Fever is a highest temperature
of 38.0 degrees or more; an event with no recorded temperature is
`N`.
