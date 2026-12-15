# Reference solution for the yamaa benchmark adam-adlb-supplb-padded-key (R track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

library(dplyr, warn.conflicts = FALSE)
library(readr)
library(tidyr)

lb <- read_csv(
  "/app/input/lb.csv",
  col_types = cols(LBSEQ = col_integer(), LBSTRESN = col_double(),
                   .default = col_character())
)
supp <- read_csv(
  "/app/input/supplb.csv",
  col_types = cols(.default = col_character())
)

# Each laboratory record's qualifiers, one column per name. IDVARVAL is
# the LBSEQ as text, sometimes padded with leading blanks, so it is read
# as a number.
qualifiers <- supp |>
  filter(RDOMAIN == "LB", IDVAR == "LBSEQ") |>
  mutate(LBSEQ = as.integer(trimws(IDVARVAL))) |>
  select(STUDYID, USUBJID, LBSEQ, QNAM, QVAL)
stopifnot(!anyDuplicated(qualifiers[c("STUDYID", "USUBJID", "LBSEQ", "QNAM")]))
qualifiers <- qualifiers |>
  pivot_wider(names_from = QNAM, values_from = QVAL)

adlb <- lb |>
  left_join(qualifiers, by = c("STUDYID", "USUBJID", "LBSEQ")) |>
  transmute(STUDYID, USUBJID, LBSEQ, PARAMCD = LBTESTCD, AVAL = LBSTRESN,
            LBCLSIG, LBCOMM)

dir.create("/app/output", showWarnings = FALSE)
write_csv(adlb, "/app/output/adlb.csv", na = "")
