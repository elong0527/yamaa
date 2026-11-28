# Reference solution for the yamaa benchmark adam-adtte-pro-deterioration
# (R track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

library(dplyr, warn.conflicts = FALSE)
library(readr)
library(lubridate, warn.conflicts = FALSE)

whole_months <- function(d1, d2) {
  m <- (year(d2) - year(d1)) * 12 + (month(d2) - month(d1))
  last <- days_in_month(d2)
  m - as.integer(day(d2) < day(d1) & day(d2) != last)
}

adsl <- read_csv(
  "/app/input/adsl.csv",
  col_types = cols(
    RANDDT = col_date(), DTHDT = col_date(), .default = col_character()
  )
)
qs <- read_csv(
  "/app/input/qs.csv",
  col_types = cols(
    QSSEQ = col_integer(), ADT = col_date(), AVAL = col_integer(),
    .default = col_character()
  )
)
ds <- read_csv(
  "/app/input/ds.csv",
  col_types = cols(
    DSSEQ = col_integer(), DSDTC = col_date(), .default = col_character()
  )
)

# Flag deteriorations as an internal step: the baseline is the earliest
# dated assessment with a score (a scoreless row cannot be the baseline:
# its null score would leave no later row able to meet the cutoff), and
# an assessment deteriorates when it is dated after the baseline and its
# score is at least 10 points below the baseline score.
baseline <- qs |>
  filter(!is.na(ADT), !is.na(AVAL)) |>
  arrange(STUDYID, USUBJID, ADT, QSSEQ) |>
  distinct(STUDYID, USUBJID, .keep_all = TRUE) |>
  select(STUDYID, USUBJID, BASEDT = ADT, BASEVAL = AVAL)

qs_flagged <- qs |>
  left_join(baseline, by = c("STUDYID", "USUBJID")) |>
  mutate(
    DETERFL = if_else(
      !is.na(ADT) & !is.na(BASEDT) & ADT > BASEDT & !is.na(AVAL) &
        AVAL <= BASEVAL - 10L,
      "Y",
      NA_character_
    )
  ) |>
  select(STUDYID, USUBJID, QSSEQ, AVISIT, ADT, AVAL, DETERFL) |>
  arrange(USUBJID, QSSEQ)

# The first deterioration per subject, earliest date then lowest sequence.
deter <- qs_flagged |>
  filter(DETERFL == "Y") |>
  arrange(STUDYID, USUBJID, ADT, QSSEQ) |>
  distinct(STUDYID, USUBJID, .keep_all = TRUE) |>
  select(STUDYID, USUBJID, DETERDT = ADT, DETERSEQ = QSSEQ)

# The first censoring reason per subject. Only progression,
# discontinuation, and withdrawal count; any other DS record is ignored.
reason <- ds |>
  filter(
    DSDECOD %in% c(
      "DISEASE PROGRESSION", "STUDY DISCONTINUATION", "WITHDRAWAL OF CONSENT"
    )
  ) |>
  arrange(STUDYID, USUBJID, DSDTC, DSSEQ) |>
  distinct(STUDYID, USUBJID, .keep_all = TRUE) |>
  select(STUDYID, USUBJID, CENSORRSNDT = DSDTC, CENSORRSN = DSDECOD)

# The latest assessment with a score dated on or before the censoring
# reason, or the latest one when the subject has no censoring reason, with
# the latest sequence breaking a tied date; a scoreless row is not an
# evaluable assessment and cannot set the censoring date.
censor_qs <- qs_flagged |>
  left_join(reason, by = c("STUDYID", "USUBJID")) |>
  filter(
    !is.na(ADT), !is.na(AVAL), is.na(CENSORRSNDT) | ADT <= CENSORRSNDT
  ) |>
  group_by(STUDYID, USUBJID) |>
  summarize(
    LASTQSLE = max(ADT),
    LASTQSSEQ = max(QSSEQ[ADT == max(ADT)]),
    .groups = "drop"
  )

adtte <- adsl |>
  left_join(deter, by = c("STUDYID", "USUBJID")) |>
  left_join(reason, by = c("STUDYID", "USUBJID")) |>
  left_join(censor_qs, by = c("STUDYID", "USUBJID")) |>
  mutate(
    STARTDT = RANDDT,
    # Deterioration wins over death on the same date. Neither counts when
    # it falls after the first censoring reason: progression,
    # discontinuation, and withdrawal are censoring reasons, never events,
    # though a same-day deterioration or death still counts.
    DETER_EVENT = !is.na(DETERDT) & (is.na(DTHDT) | DETERDT <= DTHDT) &
      (is.na(CENSORRSNDT) | DETERDT <= CENSORRSNDT),
    DEATH_EVENT = !is.na(DTHDT) &
      (is.na(CENSORRSNDT) | DTHDT <= CENSORRSNDT),
    EVENTDT = case_when(
      DETER_EVENT ~ DETERDT,
      DEATH_EVENT ~ DTHDT,
      .default = as.Date(NA)
    ),
    CENSORDT = coalesce(LASTQSLE, STARTDT),
    ADT = coalesce(EVENTDT, CENSORDT),
    AVAL = whole_months(STARTDT, ADT),
    CNSR = if_else(!is.na(EVENTDT), 0L, 1L),
    EVNTDESC = case_when(
      DETER_EVENT ~ "PRO DETERIORATION",
      DEATH_EVENT ~ "DEATH",
      .default = "CENSORED"
    ),
    CNSDTDSC = case_when(
      !is.na(EVENTDT) ~ NA_character_,
      .default = coalesce(CENSORRSN, "STUDY COMPLETION")
    ),
    SRCDOM = case_when(
      DETER_EVENT ~ "QS",
      DEATH_EVENT ~ "ADSL",
      is.na(LASTQSLE) ~ "ADSL",
      .default = "QS"
    ),
    SRCVAR = case_when(
      DETER_EVENT ~ "ADT",
      DEATH_EVENT ~ "DTHDT",
      is.na(LASTQSLE) ~ "RANDDT",
      .default = "ADT"
    ),
    SRCSEQ = case_when(
      DETER_EVENT ~ DETERSEQ,
      is.na(EVENTDT) & !is.na(LASTQSLE) ~ LASTQSSEQ,
      .default = NA_integer_
    ),
    PARAMCD = "TTDGHS",
    PARAM = "Time to Deterioration in Global Health Status (months)"
  ) |>
  select(
    STUDYID, USUBJID, PARAMCD, PARAM, STARTDT, ADT, AVAL, CNSR,
    EVNTDESC, CNSDTDSC, SRCDOM, SRCVAR, SRCSEQ
  ) |>
  arrange(USUBJID)

dir.create("/app/output", showWarnings = FALSE)
write_csv(adtte, "/app/output/adtte.csv", na = "")
