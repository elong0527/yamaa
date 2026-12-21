# Reference solution for the yamaa benchmark adam-adsl-investigator-comment (R track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

library(dplyr, warn.conflicts = FALSE)
library(readr)

dm <- read_csv(
  "/app/input/dm.csv",
  col_types = cols(.default = col_character()),
  na = ""
)
co <- read_csv(
  "/app/input/co.csv",
  col_types = cols(COSEQ = col_integer(), .default = col_character()),
  na = "",
  trim_ws = FALSE
)

# A text longer than 200 characters breaks after the last whole word
# within the first 200; the second piece drops the spaces at the break.
# Comments that need a third piece stop the run.
split_text <- function(text, piece) {
  if (is.na(text) || nchar(text) <= 200) {
    return(if (piece == 1) text else NA_character_)
  }
  ends <- gregexpr("\\S(?=\\s)", substr(text, 1, 201), perl = TRUE)[[1]]
  cut <- if (ends[1] == -1) 200 else max(ends)
  if (piece == 1) {
    substr(text, 1, cut)
  } else {
    rest <- sub("^\\s+", "", substr(text, cut + 1, nchar(text)))
    if (nchar(rest) > 200) stop("the comments need more than CMNT and CMNT1 can hold")
    rest
  }
}

# Each comment is COVAL, then COVAL1 after one space when it continues
# there; a subject's comments join in COSEQ order with "; ".
comments <- co |>
  mutate(TEXT = if_else(is.na(COVAL1) | COVAL1 == "", COVAL,
                        paste(COVAL, COVAL1))) |>
  arrange(USUBJID, COSEQ) |>
  group_by(USUBJID) |>
  summarise(CMNT = paste(TEXT, collapse = "; "), .groups = "drop")

adsl <- dm |>
  left_join(comments, by = "USUBJID") |>
  mutate(
    CMNTFL = if_else(is.na(CMNT), "N", "Y"),
    CMNT1 = vapply(CMNT, split_text, character(1), piece = 2, USE.NAMES = FALSE),
    CMNT = vapply(CMNT, split_text, character(1), piece = 1, USE.NAMES = FALSE)
  ) |>
  select(STUDYID, USUBJID, CMNT, CMNT1, CMNTFL) |>
  arrange(USUBJID)

dir.create("/app/output", showWarnings = FALSE)
write_csv(adsl, "/app/output/adsl.csv", na = "")
