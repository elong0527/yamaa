# Reference solution for the yamaa benchmark adam-advs-locf (R track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

library(dplyr, warn.conflicts = FALSE)
library(readr)
library(tidyr)

vs <- read_csv(
  "/app/input/vs.csv",
  col_types = cols(AVISITN = col_integer(), AVALCOL = col_double(), .default = col_character())
)

# Every collected record is kept as collected. The closest earlier visit
# with a value, in visit-number order, gives the carried value; a gap
# before the first stays missing.
collected <- vs |>
  arrange(USUBJID, PARAMCD, AVISITN) |>
  group_by(USUBJID, PARAMCD) |>
  mutate(CARRIED = AVALCOL) |>
  fill(CARRIED, .direction = "down") |>
  ungroup() |>
  mutate(AVAL = AVALCOL, DTYPE = NA_character_)

# A visit with no collected value and a value to carry gets an LOCF record.
carried <- collected |>
  filter(is.na(AVALCOL), !is.na(CARRIED)) |>
  mutate(AVAL = CARRIED, DTYPE = "LOCF")

advs <- bind_rows(collected, carried) |>
  mutate(
    PARAM = case_when(
      PARAMCD == "SYSBP" ~ "Systolic Blood Pressure (mmHg)",
      PARAMCD == "DIABP" ~ "Diastolic Blood Pressure (mmHg)"
    )
  ) |>
  arrange(USUBJID, PARAMCD, AVISITN, !is.na(DTYPE)) |>
  group_by(USUBJID) |>
  mutate(ASEQ = row_number()) |>
  ungroup() |>
  select(USUBJID, ASEQ, PARAMCD, PARAM, AVISITN, AVAL, DTYPE)

dir.create("/app/output", showWarnings = FALSE)
write_csv(advs, "/app/output/advs.csv", na = "")
