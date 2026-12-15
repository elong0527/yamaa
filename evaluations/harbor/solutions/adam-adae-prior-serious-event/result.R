# Reference solution for the yamaa benchmark adam-adae-prior-serious-event (R track).
#
# Written from the benchmark's full prompt and its inputs alone, as an agent
# would write it. Harbor's oracle agent runs it to check that the prompt can
# be solved and that the grader scores a correct answer 1.

library(dplyr, warn.conflicts = FALSE)
library(readr)

ae <- read_csv(
  "/app/input/ae.csv",
  col_types = cols(AESEQ = col_integer(), .default = col_character())
) |>
  mutate(ASTDT = as.Date(AESTDTC))

# A subject's events in start-date order, AESEQ ordering a same-day tie.
ordered <- ae |>
  arrange(USUBJID, ASTDT, AESEQ) |>
  group_by(USUBJID) |>
  mutate(.order = row_number()) |>
  ungroup()

# The subject's first serious event in that order.
first_sae <- ordered |>
  filter(AESER %in% "Y") |>
  distinct(USUBJID, .keep_all = TRUE) |>
  select(USUBJID, FIRST_SAEDECOD = AEDECOD, FIRST_SAESEQ = AESEQ)

adae <- ordered |>
  left_join(first_sae, by = "USUBJID") |>
  group_by(USUBJID) |>
  mutate(
    # The position of the most recent earlier serious event.
    prior_pos = sapply(
      .order,
      function(o) {
        earlier <- .order[AESER %in% "Y" & .order < o]
        if (length(earlier) == 0L) NA_integer_ else max(earlier)
      }
    ),
    PRIOR_SAEDECOD = AEDECOD[match(prior_pos, .order)],
    PRIOR_SAESEQ = AESEQ[match(prior_pos, .order)],
    PREV_AEDECOD = lag(AEDECOD)
  ) |>
  ungroup() |>
  mutate(
    # A serious event leaves its own prior and first fields empty.
    PRIOR_SAEFL = if_else(
      AESER %in% "N" & !is.na(prior_pos),
      "Y",
      NA_character_
    ),
    PRIOR_SAEDECOD = if_else(AESER %in% "N", PRIOR_SAEDECOD, NA_character_),
    PRIOR_SAESEQ = if_else(AESER %in% "N", PRIOR_SAESEQ, NA_integer_),
    FIRST_SAEDECOD = if_else(AESER %in% "N", FIRST_SAEDECOD, NA_character_),
    FIRST_SAESEQ = if_else(AESER %in% "N", FIRST_SAESEQ, NA_integer_)
  ) |>
  select(
    STUDYID, USUBJID, AESEQ, AEDECOD, AESER, ASTDT, PRIOR_SAEFL,
    PRIOR_SAEDECOD, PRIOR_SAESEQ, FIRST_SAEDECOD, FIRST_SAESEQ, PREV_AEDECOD
  )

dir.create("/app/output", showWarnings = FALSE)
write_csv(adae, "/app/output/adae.csv", na = "")
