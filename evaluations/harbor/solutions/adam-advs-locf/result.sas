/* opensas reference solution for the yamaa benchmark adam-advs-locf.
   Reads the benchmark inputs and derives the requested output.
   Execute with the existing opensas runtime: opensas /app/output/result.sas. */

data vs;
  length USUBJID PARAMCD $1024;
  infile "/app/input/vs.csv" dsd dlm="," firstobs=2 truncover lrecl=32767;
  input USUBJID : $char1024. PARAMCD : $char1024. AVISITN AVALCOL;
run;

/* Every collected record is kept as collected; a visit with no collected
   value and an earlier value to carry also gets an LOCF record. */
proc sort data=vs out=ordered; by USUBJID PARAMCD AVISITN; run;
data result;
  length PARAM $40 DTYPE $4;
  set ordered; by USUBJID PARAMCD;
  retain carried;
  if first.PARAMCD then carried=.;
  if PARAMCD='SYSBP' then PARAM='Systolic Blood Pressure (mmHg)';
  else if PARAMCD='DIABP' then PARAM='Diastolic Blood Pressure (mmHg)';
  AVAL=AVALCOL; DTYPE=''; output;
  if missing(AVALCOL) and not missing(carried) then do;
    AVAL=carried; DTYPE='LOCF'; output;
  end;
  if not missing(AVALCOL) then carried=AVALCOL;
run;

/* ASEQ numbers each subject's records in that order. */
data numbered; set result; by USUBJID; if first.USUBJID then ASEQ=0; ASEQ+1; run;

proc sql;
  create table final as select USUBJID, ASEQ, PARAMCD, PARAM, AVISITN, AVAL, DTYPE from numbered;
quit;
proc export data=final outfile="/app/output/advs.csv" dbms=csv replace; run;
