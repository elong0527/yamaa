# Reference solution for the yamaa benchmark adam-adlb-parameter-names (R track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

library(dplyr, warn.conflicts = FALSE)
library(readr)

lb <- read_csv(
  "/app/input/lb.csv",
  col_types = cols(.default = col_character())
)

param <- c(
  ALT = "Alanine Aminotransferase (U/L)",
  AST = "Aspartate Aminotransferase (U/L)"
)
adlb <- lb |>
  mutate(
    visitnum = as.numeric(VISITNUM),
    ADY = as.integer(LBDY)
  ) |>
  transmute(
    STUDYID,
    USUBJID,
    LBSEQ = as.integer(LBSEQ),
    PARAMCD = LBTESTCD,
    PARAM = unname(param[LBTESTCD]),
    VISITNUM,
    VISIT,
    ADY,
    # A scheduled visit has a whole visit number and keeps it; an
    # unscheduled visit takes the analysis visit whose window holds its day.
    AVISITN = case_when(
      visitnum == floor(visitnum) ~ as.integer(visitnum),
      !is.na(ADY) & ADY <= 1 ~ 1L,
      !is.na(ADY) & ADY >= 2 & ADY <= 21 ~ 2L,
      .default = 99L
    ),
    AVISIT = case_when(
      AVISITN == 1 ~ "Baseline",
      AVISITN == 2 ~ "Week 2",
      AVISITN == 99 ~ "Unscheduled"
    ),
    AVAL = as.numeric(LBSTRESN)
  )

dir.create("/app/output", showWarnings = FALSE)
write_csv(adlb, "/app/output/adlb.csv", na = "")
