/* opensas reference solution for the yamaa benchmark sdtm-dm-no-deaths.
   Reads the benchmark inputs and derives the requested output.
   Execute with the existing opensas runtime: opensas /app/output/result.sas. */

data dm_raw;
  length STUDYID USUBJID DTHDAT $1024;
  infile "/app/input/dm_raw.csv" dsd dlm="," firstobs=2 truncover lrecl=32767;
  input STUDYID : $char1024. USUBJID : $char1024. DTHDAT : $char1024.;
run;

data ex;
  length STUDYID USUBJID EXTRT EXSTDTC $1024;
  infile "/app/input/ex.csv" dsd dlm="," firstobs=2 truncover lrecl=32767;
  input STUDYID : $char1024. USUBJID : $char1024. EXSEQ EXTRT : $char1024. EXSTDTC : $char1024.;
run;

/* The reference start date is the earliest exposure start date. */
proc sql;
  create table first_dose as select STUDYID, USUBJID, min(EXSTDTC) as RFSTDTC length=1024
    from ex where not missing(EXSTDTC) group by STUDYID, USUBJID;
  create table joined as select a.*, b.RFSTDTC from dm_raw a left join first_dose b
    on a.STUDYID=b.STUDYID and a.USUBJID=b.USUBJID;
quit;

data result;
  set joined;
  length DOMAIN $2 DTHDTC $1024 DTHFL $1;
  DOMAIN = 'DM';
  DTHDTC = DTHDAT;
  if not missing(DTHDTC) then DTHFL = 'Y';
run;

proc sql;
  create table final as select STUDYID, DOMAIN, USUBJID, RFSTDTC, DTHDTC, DTHFL from result;
quit;
proc export data=final outfile="/app/output/dm.csv" dbms=csv replace; run;
