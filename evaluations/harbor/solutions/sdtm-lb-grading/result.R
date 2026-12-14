# Reference solution for the yamaa benchmark sdtm-lb-grading (R track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

library(dplyr, warn.conflicts = FALSE)
library(readr)

raw <- read_csv(
  "/app/input/lb_raw.csv",
  col_types = cols(
    LBSEQ = col_integer(),
    LBSTRESN = col_double(),
    LBSTNRLO = col_double(),
    .default = col_character()
  )
)

# The fixed CTCAE v5.0 bands first; grade 1 then runs up to below the
# record's lower limit of normal, and grade 0 is at or above it.
toxgrade <- function(test, value, lower_normal) {
  if (is.na(value)) return(NA_character_)
  if (test == "ANC") {
    if (value < 0.5) return("4")
    if (value < 1.0) return("3")
    if (value < 1.5) return("2")
  } else if (test == "HGB") {
    if (value < 8.0) return("3")
    if (value < 10.0) return("2")
  } else {
    return(NA_character_)
  }
  if (is.na(lower_normal)) return(NA_character_)
  if (value < lower_normal) return("1")
  "0"
}

lb <- raw |>
  filter(LBTESTCD %in% c("ANC", "HGB")) |>
  rowwise() |>
  mutate(LBTOXGR = toxgrade(LBTESTCD, LBSTRESN, LBSTNRLO)) |>
  ungroup() |>
  mutate(DOMAIN = "LB") |>
  select(
    STUDYID, DOMAIN, USUBJID, LBSEQ, LBTESTCD, LBSTRESN, LBSTNRLO, LBTOXGR
  ) |>
  arrange(STUDYID, USUBJID, LBSEQ)

dir.create("/app/output", showWarnings = FALSE)
write_csv(lb, "/app/output/lb.csv", na = "")
