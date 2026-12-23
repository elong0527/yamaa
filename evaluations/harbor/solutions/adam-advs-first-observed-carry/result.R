# Reference solution for the yamaa benchmark adam-advs-first-observed-carry (R track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

library(dplyr, warn.conflicts = FALSE)
library(readr)

vs <- read_csv(
  "/app/input/vs.csv",
  col_types = cols(
    AVISITN = col_integer(), ADT = col_date(), AVAL = col_double(),
    .default = col_character()
  )
)
adsl <- read_csv(
  "/app/input/adsl.csv",
  col_types = cols(TRTSDT = col_date(), .default = col_character())
) |>
  select(STUDYID, USUBJID, TRTSDT)

vs <- vs |> left_join(adsl, by = c("STUDYID", "USUBJID"))

# The first visit with a result on or before the first dose, for each
# subject and parameter.
firsts <- vs |>
  filter(!is.na(AVAL), !is.na(ADT), !is.na(TRTSDT), ADT <= TRTSDT) |>
  arrange(STUDYID, USUBJID, PARAMCD, AVISITN) |>
  distinct(STUDYID, USUBJID, PARAMCD, .keep_all = TRUE) |>
  select(STUDYID, USUBJID, PARAMCD, FIRST_AVAL = AVAL, FIRST_VISIT = AVISITN)

# That visit is the baseline record, and its result is BASE on every record
# of the subject and parameter.
advs <- vs |>
  left_join(firsts, by = c("STUDYID", "USUBJID", "PARAMCD")) |>
  mutate(
    PARAM = case_when(
      PARAMCD == "SYSBP" ~ "Systolic Blood Pressure (mmHg)",
      PARAMCD == "DIABP" ~ "Diastolic Blood Pressure (mmHg)"
    ),
    ABLFL = if_else(
      !is.na(AVAL) & !is.na(FIRST_VISIT) & AVISITN == FIRST_VISIT,
      "Y", NA_character_
    ),
    BASE = FIRST_AVAL
  ) |>
  arrange(USUBJID, PARAMCD, AVISITN) |>
  select(STUDYID, USUBJID, PARAMCD, PARAM, AVISITN, ADT, TRTSDT, AVAL, ABLFL, BASE)

dir.create("/app/output", showWarnings = FALSE)
write_csv(advs, "/app/output/advs.csv", na = "")
