# Reference solution for the yamaa benchmark adam-adpp-period-treatment (R track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

library(dplyr, warn.conflicts = FALSE)
library(readr)

pp <- read_csv(
  "/app/input/pp.csv",
  col_types = cols(PPSTRESN = col_double(), .default = col_character())
)
adsl <- read_csv("/app/input/adsl.csv", col_types = cols(.default = col_character()))
ex <- read_csv(
  "/app/input/ex.csv",
  col_types = cols(EXDOSE = col_double(), .default = col_character())
)

# PP holds minutes and ADSL seconds.
ref_dtm <- function(x) as.POSIXct(x, format = "%Y-%m-%dT%H:%M", tz = "UTC")
as_dtm <- function(x) as.POSIXct(x, format = "%Y-%m-%dT%H:%M:%S", tz = "UTC")

# The subject's dose that starts exactly at the reference date and time,
# for its dose and unit only.
doses <- ex |>
  transmute(USUBJID, PPRFTDTC = EXSTDTC, DOSEA = EXDOSE, DOSEU = EXDOSU)

# The ADSL period whose start and end, both included, hold the reference
# date and time, and the treatment actually given in it.
adpp <- pp |>
  left_join(adsl, by = c("STUDYID", "USUBJID")) |>
  left_join(doses, by = c("USUBJID", "PPRFTDTC")) |>
  mutate(
    REF = ref_dtm(PPRFTDTC),
    APERIOD = case_when(
      REF >= as_dtm(AP01SDTM) & REF <= as_dtm(AP01EDTM) ~ 1L,
      REF >= as_dtm(AP02SDTM) & REF <= as_dtm(AP02EDTM) ~ 2L
    ),
    TRTA = case_when(APERIOD == 1L ~ TRT01A, APERIOD == 2L ~ TRT02A)
  ) |>
  transmute(
    STUDYID, USUBJID,
    PARCAT1 = PPCAT, PARAMCD = PPTESTCD, PARAM = PPTEST, PPRFTDTC,
    APERIOD, TRTA, DOSEA, DOSEU,
    AVAL = PPSTRESN, AVALU = PPSTRESU
  )

dir.create("/app/output", showWarnings = FALSE)
write_csv(adpp, "/app/output/adpp.csv", na = "")
