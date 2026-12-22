# Reference solution for the yamaa benchmark sdtm-dm-odm-snapshot (R track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

library(dplyr, warn.conflicts = FALSE)
library(readr)
library(tidyr)

odm <- read_csv(
  "/app/input/odm.csv",
  col_types = cols(.default = col_character())
)

# One row per subject; an item recorded without a value stays missing.
dm <- odm |>
  pivot_wider(
    id_cols = c(StudyOID, SubjectKey),
    names_from = ItemOID,
    values_from = Value
  ) |>
  transmute(
    STUDYID = StudyOID,
    DOMAIN = "DM",
    USUBJID = paste(StudyOID, SubjectKey, sep = "-"),
    SUBJID = SubjectKey,
    BRTHDTC = `IT.DM.BRTHDAT`,
    AGE = as.integer(`IT.DM.AGE`),
    AGEU = if_else(is.na(AGE), NA_character_, "YEARS"),
    SEX = `IT.DM.SEX`
  )

dir.create("/app/output", showWarnings = FALSE)
write_csv(dm, "/app/output/dm.csv", na = "")
