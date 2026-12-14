# Reference solution for the yamaa benchmark adam-adae-protocol-review (R track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

library(dplyr, warn.conflicts = FALSE)
library(readr)
library(stringr)

ae <- read_csv(
  "/app/input/ae.csv",
  col_types = cols(
    AESEQ = col_integer(), MAXTEMP = col_double(), .default = col_character()
  )
)

opens <- as.POSIXct("2025-01-01 09:30:00", tz = "UTC")

adae <- ae |>
  mutate(
    # The date of the collected start, with or without a time.
    ASTDT = as.Date(str_extract(AESTDTC, "^\\d{4}-\\d{2}-\\d{2}")),
    # The start as a date and time only when a time was collected; a start
    # without seconds falls on second zero.
    start_time = case_when(
      str_detect(AESTDTC, "T\\d{2}:\\d{2}:\\d{2}$") ~ AESTDTC,
      str_detect(AESTDTC, "T\\d{2}:\\d{2}$") ~ paste0(AESTDTC, ":00"),
      .default = NA_character_
    ),
    moment = as.POSIXct(start_time, format = "%Y-%m-%dT%H:%M:%S", tz = "UTC"),
    ASTDTM = if_else(
      is.na(moment), NA_character_, format(moment, "%Y-%m-%dT%H:%M:%S")
    ),
    # From 09:30 on 1 January 2025 through 31 January 2025; on 1 January only
    # a collected time can place the start.
    in_window = case_when(
      is.na(ASTDT) ~ FALSE,
      ASTDT == as.Date("2025-01-01") ~ !is.na(moment) & moment >= opens,
      .default = ASTDT > as.Date("2025-01-01") & ASTDT <= as.Date("2025-01-31")
    ),
    # The infusion-reaction log: AESPID begins with the literal text INF_.
    log_ok = str_starts(coalesce(AESPID, ""), fixed("INF_")),
    fever = !is.na(MAXTEMP) & MAXTEMP >= 38.0,
    REVIEWFL = if_else(in_window & log_ok & fever, "Y", "N")
  ) |>
  select(STUDYID, USUBJID, AESEQ, AESPID, ASTDT, ASTDTM, REVIEWFL)

dir.create("/app/output", showWarnings = FALSE)
write_csv(adae, "/app/output/adae.csv", na = "")
