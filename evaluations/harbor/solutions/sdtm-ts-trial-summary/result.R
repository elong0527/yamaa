protocol <- read.csv("/app/input/protocol.csv", stringsAsFactors = FALSE, check.names = FALSE,
                     colClasses = "character")
rows <- lapply(seq_len(nrow(protocol)), function(i) {
  p <- protocol[i, ]
  data.frame(
    STUDYID = rep(p$Study, 8),
    DOMAIN = rep("TS", 8),
    TSSEQ = 1:8,
    TSPARMCD = c("TITLE", "TPHASE", "RANDOM", "PLANSUB", "TBLIND", "SPONSOR", "SSTDTC", "SENDTC"),
    TSPARM = c("Trial Title", "Trial Phase Classification", "Trial is Randomized", "Planned Number of Subjects",
               "Trial Blinding Schema", "Clinical Study Sponsor", "Study Start Date", "Study End Date"),
    TSVAL = c(p$Title,
              if (p$Phase == "Phase 2") "PHASE II TRIAL" else NA_character_,
              if (p$Randomized == "Yes") "Y" else NA_character_,
              as.character(as.integer(p$PlannedSubjects)),
              if (p$Blinding == "Double-blind") "DOUBLE BLIND" else NA_character_,
              p$Sponsor,
              format(as.Date(p$StudyStart), "%Y-%m-%d"),
              format(as.Date(p$StudyEnd), "%Y-%m-%d")),
    TSVALCD = c(NA_character_, if (p$Phase == "Phase 2") "C15601" else NA_character_,
                if (p$Randomized == "Yes") "C49488" else NA_character_, NA_character_,
                if (p$Blinding == "Double-blind") "C15228" else NA_character_,
                p$SponsorDUNS, NA_character_, NA_character_),
    TSVCDREF = c(NA_character_, "CDISC", "CDISC", NA_character_, "CDISC", "DUNS", "ISO 8601", "ISO 8601"),
    stringsAsFactors = FALSE
  )
})
ts <- do.call(rbind, rows)
write.csv(ts, "/app/output/ts.csv", row.names = FALSE, na = "")
stopifnot(identical(names(ts), c("STUDYID", "DOMAIN", "TSSEQ", "TSPARMCD", "TSPARM", "TSVAL", "TSVALCD", "TSVCDREF")),
          nrow(ts) == 8L * nrow(protocol), !anyNA(ts$TSVAL))
