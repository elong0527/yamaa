# Reference solution for the yamaa benchmark sdtm-ds-sequence (R track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

library(dplyr, warn.conflicts = FALSE)
library(readr)

ds_raw <- read_csv(
  "/app/input/ds_raw.csv",
  col_types = cols(.default = col_character())
)

# DSDTC keeps the date exactly as collected, a partial date included; ISO
# 8601 text sorts in time order, so DSSEQ follows it.
ds <- ds_raw |>
  mutate(
    DOMAIN = "DS",
    STUDYID = STUDY,
    USUBJID = PATNUM,
    DSCAT = if_else(
      DSDECOD %in% c("INFORMED CONSENT OBTAINED", "RANDOMIZED"),
      "PROTOCOL MILESTONE",
      "DISPOSITION EVENT"
    ),
    DSDTC = DSDTCOL
  ) |>
  arrange(STUDYID, USUBJID, DSDTC) |>
  group_by(STUDYID, USUBJID) |>
  mutate(DSSEQ = row_number()) |>
  ungroup() |>
  select(STUDYID, DOMAIN, USUBJID, DSSEQ, DSDECOD, DSCAT, DSDTC)

dir.create("/app/output", showWarnings = FALSE)
write_csv(ds, "/app/output/ds.csv", na = "")
