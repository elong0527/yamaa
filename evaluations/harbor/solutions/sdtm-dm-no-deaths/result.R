# Reference solution for the yamaa benchmark sdtm-dm-no-deaths (R track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

library(dplyr, warn.conflicts = FALSE)
library(readr)

dm_raw <- read_csv(
  "/app/input/dm_raw.csv",
  col_types = cols(.default = col_character())
)

ex <- read_csv(
  "/app/input/ex.csv",
  col_types = cols(.default = col_character())
)

# The reference start date is the earliest exposure start date.
first_dose <- ex |>
  filter(!is.na(EXSTDTC)) |>
  group_by(STUDYID, USUBJID) |>
  summarise(RFSTDTC = min(EXSTDTC), .groups = "drop")

dm <- dm_raw |>
  left_join(first_dose, by = c("STUDYID", "USUBJID")) |>
  mutate(
    DOMAIN = "DM",
    DTHDTC = DTHDAT,
    DTHFL = ifelse(!is.na(DTHDTC), "Y", NA_character_)
  ) |>
  select(STUDYID, DOMAIN, USUBJID, RFSTDTC, DTHDTC, DTHFL)

dir.create("/app/output", showWarnings = FALSE)
write_csv(dm, "/app/output/dm.csv", na = "")
