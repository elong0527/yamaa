/* opensas reference solution for the yamaa benchmark sdtm-ds-sequence.
   Reads the benchmark inputs and derives the requested output.
   Execute with the existing opensas runtime: opensas /app/output/result.sas. */

data ds_raw;
  length STUDY PATNUM INSTANCE DSDECOD DSDTCOL $1024;
  infile "/app/input/ds_raw.csv" dsd dlm="," firstobs=2 truncover lrecl=32767;
  input STUDY : $char1024. PATNUM : $char1024. INSTANCE : $char1024. DSDECOD : $char1024. DSDTCOL : $char1024.;
run;

/* DSDTC keeps the date exactly as collected, a partial date included; ISO
   8601 text sorts in time order, so DSSEQ follows it. */
data prepared; set ds_raw; length DOMAIN $2 STUDYID USUBJID DSCAT DSDTC $1024; DOMAIN='DS'; STUDYID=STUDY; USUBJID=PATNUM; DSDTC=DSDTCOL;
if DSDECOD in ('INFORMED CONSENT OBTAINED', 'RANDOMIZED') then DSCAT='PROTOCOL MILESTONE'; else DSCAT='DISPOSITION EVENT';
NODATE=missing(DSDTC);
run;
proc sort data=prepared; by STUDYID USUBJID NODATE DSDTC; run;
data result; set prepared; by STUDYID USUBJID; retain DSSEQ;
  if first.USUBJID then DSSEQ=0;
  DSSEQ+1;
run;

proc sql;
  create table final as select STUDYID, DOMAIN, USUBJID, DSSEQ, DSDECOD, DSCAT, DSDTC from result;
quit;
proc export data=final outfile="/app/output/ds.csv" dbms=csv replace; run;
