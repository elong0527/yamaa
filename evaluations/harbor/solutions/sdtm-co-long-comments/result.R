# Reference solution for the yamaa benchmark sdtm-co-long-comments (R track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

# Build the SDTM CO (Comments) domain from CO_RAW.
# One record per subject per collected comment number; blank comments dropped.
# Comment text is split into pieces of at most 200 characters, each ending
# after the last whole word that fits: COVAL, COVAL1 and COVAL2.

suppressPackageStartupMessages({
  library(dplyr)
  library(readr)
})

in_path  <- "/app/input/co_raw.csv"
out_path <- "/app/output/co.csv"

raw <- read_csv(
  in_path,
  col_types = cols(.default = col_character()),
  na = character(),          # keep text exactly as collected
  trim_ws = FALSE,
  locale = locale(encoding = "UTF-8")
)

# The pieces of one comment: each ends after the last word that ends within
# its first `width` characters, and the spaces at the break belong to
# neither piece. A word longer than `width` is cut after `width` characters.
split_comment <- function(x, width = 200) {
  pieces <- character()
  rest <- x
  while (nchar(rest) > width) {
    head <- substr(rest, 1, width + 1)
    ends <- gregexpr("[^[:space:]][[:space:]]", head)[[1]]
    ends <- ends[ends > 0]
    pos <- if (length(ends) == 0) width else max(ends)
    pieces <- c(pieces, substr(rest, 1, pos))
    rest <- sub("^[[:space:]]+", "", substr(rest, pos + 1, nchar(rest)))
  }
  if (nchar(rest) > 0) pieces <- c(pieces, rest)
  if (length(pieces) > 3) stop("a comment needs more than three pieces")
  pieces
}

piece <- function(x, n) {
  vapply(x, function(text) {
    p <- split_comment(text)
    if (length(p) >= n) p[[n]] else NA_character_
  }, character(1), USE.NAMES = FALSE)
}

co <- raw %>%
  mutate(COMMENT = ifelse(is.na(COMMENT), "", COMMENT)) %>%
  filter(trimws(COMMENT) != "") %>%
  transmute(
    STUDYID = STUDYID,
    DOMAIN  = "CO",
    USUBJID = USUBJID,
    COSEQ   = as.integer(COSEQ),
    COVAL   = piece(COMMENT, 1L),
    COVAL1  = piece(COMMENT, 2L),
    COVAL2  = piece(COMMENT, 3L)
  ) %>%
  arrange(STUDYID, USUBJID, COSEQ)

write_csv(co, out_path, na = "")
