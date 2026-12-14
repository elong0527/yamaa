/* opensas reference solution for the yamaa benchmark adam-adae-protocol-review.
   Reads the benchmark inputs and derives the requested output.
   Execute with the existing opensas runtime: opensas /app/output/result.sas. */

data ae;
  length STUDYID USUBJID AETERM AESPID AESTDTC MAXTEMP $1024;
  infile "/app/input/ae.csv" dsd dlm="," firstobs=2 truncover lrecl=32767;
  input STUDYID : $char1024. USUBJID : $char1024. AESEQ AETERM : $char1024. AESPID : $char1024. AESTDTC : $char1024. MAXTEMP : $char1024.;
run;

data result;
  length ASTDT $10 ASTDTM $19 REVIEWFL $1;
  set ae;
  ASTDT=''; ASTDTM='';
  if lengthn(AESTDTC)>=10 then ASTDT=substr(AESTDTC,1,10);
  /* A start with a time; one collected without seconds falls on second zero. */
  if lengthn(AESTDTC)=16 then ASTDTM=cats(AESTDTC,':00');
  else if lengthn(AESTDTC)=19 then ASTDTM=AESTDTC;
  /* From 09:30 on 1 January 2025 through 31 January 2025; on 1 January only
     a collected time can place the start. */
  INWINDOW=0;
  if ASTDT='2025-01-01' then INWINDOW=(not missing(ASTDTM) and ASTDTM>='2025-01-01T09:30:00');
  else if ASTDT>'2025-01-01' and ASTDT<='2025-01-31' then INWINDOW=1;
  /* The infusion-reaction log: AESPID begins with the literal text INF_. */
  INFLOG=0;
  if lengthn(AESPID)>=4 then INFLOG=(substr(AESPID,1,4)='INF_');
  REVIEWFL='N';
  if INWINDOW=1 and INFLOG=1 and not missing(MAXTEMP) and input(MAXTEMP,?? best32.)>=38.0 then REVIEWFL='Y';
run;

proc sql;
  create table final as select STUDYID, USUBJID, AESEQ, AESPID, ASTDT, ASTDTM, REVIEWFL from result;
quit;
proc export data=final outfile="/app/output/adae.csv" dbms=csv replace; run;
