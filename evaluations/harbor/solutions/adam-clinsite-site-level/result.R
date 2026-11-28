# Reference solution for the yamaa benchmark adam-clinsite-site-level (R track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

library(dplyr, warn.conflicts = FALSE)
library(readr)

subj <- read_csv(
  "/app/input/adsl.csv",
  col_types = cols(.default = col_character())
)

clinsite <- subj |>
  # One record per site and arm; the site key stays text so leading zeros
  # survive.
  group_by(STUDYID, SITENUM, ARM) |>
  summarise(
    # Treated subjects, then all enrolled subjects, in the arm at the site.
    # A blank (missing) SAFFL counts as not "Y" so it cannot turn the
    # treated count missing.
    SAFPOP = sum(!is.na(SAFFL) & SAFFL == "Y"),
    ENRLPOP = n(),
    .groups = "drop"
  ) |>
  rename(SITEID = SITENUM) |>
  select(STUDYID, SITEID, ARM, SAFPOP, ENRLPOP) |>
  arrange(SITEID, ARM)

dir.create("/app/output", showWarnings = FALSE)
write_csv(clinsite, "/app/output/clinsite.csv", na = "")
