# Reference solution for the yamaa benchmark adam-advs-locf-record (R track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

library(dplyr, warn.conflicts = FALSE)
library(purrr)
library(readr)
library(tidyr)

plan <- read_csv(
  "/app/input/plan.csv",
  col_types = cols(AVISITN = col_integer(), .default = col_character())
)
vs <- read_csv(
  "/app/input/vs.csv",
  col_types = cols(
    AVISITN = col_integer(), AVAL = col_double(), ADT = col_date(),
    VSSEQ = col_integer(), .default = col_character()
  )
)

# Only results selected for analysis can be carried.
candidates <- vs |>
  filter(ANL01FL %in% "Y", !is.na(AVAL))

# The latest non-missing selected result at or before the planned visit:
# the highest visit number, then the highest sequence number.
pick_donor <- function(usubjid, paramcd, avisitn) {
  donor <- candidates |>
    filter(USUBJID == usubjid, PARAMCD == paramcd, AVISITN <= avisitn) |>
    arrange(AVISITN, VSSEQ) |>
    slice_tail(n = 1)
  if (nrow(donor) == 0) {
    tibble::tibble(
      AVAL = NA_real_, ADT = as.Date(NA), SRCSEQ = NA_integer_,
      DTYPE = NA_character_
    )
  } else {
    # A value carried from an earlier visit is an LOCF record.
    donor |>
      mutate(DTYPE = if_else(AVISITN < avisitn, "LOCF", NA_character_)) |>
      select(AVAL, ADT, SRCSEQ = VSSEQ, DTYPE)
  }
}

advs <- plan |>
  arrange(USUBJID, PARAMCD, AVISITN) |>
  mutate(donor = pmap(list(USUBJID, PARAMCD, AVISITN), pick_donor)) |>
  unnest(donor) |>
  mutate(
    PARAM = case_when(
      PARAMCD == "SYSBP" ~ "Systolic Blood Pressure (mmHg)",
      PARAMCD == "DIABP" ~ "Diastolic Blood Pressure (mmHg)"
    )
  ) |>
  select(USUBJID, PARAMCD, PARAM, AVISITN, AVAL, ADT, SRCSEQ, DTYPE)

dir.create("/app/output", showWarnings = FALSE)
write_csv(advs, "/app/output/advs.csv", na = "")
