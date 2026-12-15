# Create the ALT analysis dataset from the supplied subject and laboratory data.
options(stringsAsFactors = FALSE)
adsl <- read.csv("/app/input/adsl.csv", na.strings = c("", "NA"), check.names = FALSE)
lb <- read.csv("/app/input/lb.csv", na.strings = c("", "NA"), check.names = FALSE)
lb <- lb[lb$LBTESTCD == "ALT" & !is.na(lb$LBTESTCD), , drop = FALSE]

subject_key <- paste(adsl$STUDYID, adsl$USUBJID, sep = "\r")
stopifnot(!anyDuplicated(subject_key))
subject_match <- match(paste(lb$STUDYID, lb$USUBJID, sep = "\r"), subject_key)
stopifnot(!anyNA(subject_match))

adt <- as.Date(substr(lb$LBDTC, 1L, 10L))
trtsdt <- as.Date(adsl$TRTSDT[subject_match])
day_difference <- as.integer(adt - trtsdt)
ady <- ifelse(is.na(day_difference), NA_integer_,
              ifelse(day_difference >= 0L, day_difference + 1L, day_difference))
aval <- as.numeric(lb$LBSTRESN)

out <- data.frame(
  STUDYID = lb$STUDYID,
  USUBJID = lb$USUBJID,
  PARAMCD = lb$LBTESTCD,
  PARAM = "Alanine Aminotransferase (U/L)",
  ADT = adt,
  TRT01A = adsl$TRT01A[subject_match],
  ADY = as.integer(ady),
  AVAL = aval,
  ABLFL = "",
  BASE = NA_real_,
  CHG = NA_real_,
  check.names = FALSE
)
parameter_key <- paste(out$STUDYID, out$USUBJID, out$PARAMCD, sep = "\r")
# Baseline: the latest record with a result on or before the first
# treatment date.
eligible <- !is.na(aval) & !is.na(adt) & !is.na(trtsdt) & adt <= trtsdt
for (key in unique(parameter_key)) {
  rows <- which(parameter_key == key)
  candidates <- rows[eligible[rows]]
  if (length(candidates) > 0L) {
    baseline_rows <- candidates[adt[candidates] == max(adt[candidates])]
    stopifnot(length(baseline_rows) == 1L)
    out$ABLFL[baseline_rows] <- "Y"
    out$BASE[rows] <- out$AVAL[baseline_rows]
  }
}
# Change on every record other than the baseline record.
out$CHG <- ifelse(out$ABLFL != "Y", out$AVAL - out$BASE, NA_real_)
out <- out[order(out$STUDYID, out$USUBJID, out$PARAMCD, out$ADT), , drop = FALSE]
stopifnot(!anyDuplicated(out[c("STUDYID", "USUBJID", "PARAMCD", "ADT")]))
write.csv(out, "/app/output/adlb.csv", row.names = FALSE, na = "")
