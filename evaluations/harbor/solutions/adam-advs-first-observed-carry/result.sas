/* opensas reference solution for the yamaa benchmark adam-advs-first-observed-carry.
   Reads the benchmark inputs and derives the requested output.
   Execute with the existing opensas runtime: opensas /app/output/result.sas. */

data vs;
  length STUDYID USUBJID PARAMCD ADT $1024;
  infile "/app/input/vs.csv" dsd dlm="," firstobs=2 truncover lrecl=32767;
  input STUDYID : $char1024. USUBJID : $char1024. PARAMCD : $char1024. AVISITN ADT : $char1024. AVAL;
run;

data adsl;
  length STUDYID USUBJID TRTSDT $1024;
  infile "/app/input/adsl.csv" dsd dlm="," firstobs=2 truncover lrecl=32767;
  input STUDYID : $char1024. USUBJID : $char1024. TRTSDT : $char1024.;
run;

/* ISO dates compare as text, so a result dated on or before TRTSDT is
   before treatment. The first such visit with a result is the baseline
   record, and its result is BASE on every record of the subject and
   parameter. */
proc sql;
  create table withstart as select a.*, b.TRTSDT
    from vs as a left join adsl as b
    on a.STUDYID=b.STUDYID and a.USUBJID=b.USUBJID;
  create table firsts as select STUDYID, USUBJID, PARAMCD, min(AVISITN) as FIRSTVIS
    from withstart
    where not missing(AVAL) and not missing(ADT) and not missing(TRTSDT) and ADT <= TRTSDT
    group by STUDYID, USUBJID, PARAMCD;
  create table joined as select a.*, b.FIRSTVIS, c.AVAL as BASE
    from withstart as a
    left join firsts as b on a.STUDYID=b.STUDYID and a.USUBJID=b.USUBJID and a.PARAMCD=b.PARAMCD
    left join withstart as c on b.STUDYID=c.STUDYID and b.USUBJID=c.USUBJID and b.PARAMCD=c.PARAMCD and b.FIRSTVIS=c.AVISITN and not missing(c.AVAL);
quit;
data result;
  length PARAM $40 ABLFL $1;
  set joined;
  if PARAMCD='SYSBP' then PARAM='Systolic Blood Pressure (mmHg)';
  else if PARAMCD='DIABP' then PARAM='Diastolic Blood Pressure (mmHg)';
  if not missing(AVAL) and AVISITN=FIRSTVIS then ABLFL='Y';
run;
proc sort data=result; by STUDYID USUBJID PARAMCD AVISITN; run;

proc sql;
  create table final as select STUDYID, USUBJID, PARAMCD, PARAM, AVISITN, ADT, TRTSDT, AVAL, ABLFL, BASE from result;
quit;
proc export data=final outfile="/app/output/advs.csv" dbms=csv replace; run;
