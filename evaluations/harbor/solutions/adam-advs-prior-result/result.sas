/* opensas reference solution for the yamaa benchmark adam-advs-prior-result.
   Reads the benchmark inputs and derives the requested output.
   Execute with the existing opensas runtime: opensas /app/output/result.sas. */

data vs;
  length STUDYID USUBJID PARAMCD AVALC $1024;
  infile "/app/input/vs.csv" dsd dlm="," firstobs=2 truncover lrecl=32767;
  input STUDYID : $char1024. USUBJID : $char1024. VSSEQ PARAMCD : $char1024. AVISITN AVALC : $char1024.;
run;

data ordered; set vs; ordinal=_n_; novisit=missing(AVISITN); run;
proc sort data=ordered; by STUDYID USUBJID PARAMCD novisit AVISITN ordinal; run;
data result;
  length PRVAVALC carried $1024 PARAM $40;
  retain carried;
  set ordered; by STUDYID USUBJID PARAMCD;
  if first.PARAMCD then carried='';
  PRVAVALC=carried;
  if PARAMCD='SYSBPINT' then PARAM='Systolic Blood Pressure Interpretation';
  else if PARAMCD='DIABPINT' then PARAM='Diastolic Blood Pressure Interpretation';
  if not missing(AVALC) then carried=AVALC;
run;

proc sql;
  create table final as select STUDYID, USUBJID, VSSEQ, PARAMCD, PARAM, AVISITN, AVALC, PRVAVALC from result;
quit;
proc export data=final outfile="/app/output/advs.csv" dbms=csv replace; run;
