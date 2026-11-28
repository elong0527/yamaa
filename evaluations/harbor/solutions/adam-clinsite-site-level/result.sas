/* opensas reference solution for the yamaa benchmark adam-clinsite-site-level.
   Reads the benchmark inputs and derives the requested output.
   Execute with the existing opensas runtime: opensas /app/output/result.sas. */

data adsl;
  length STUDYID USUBJID SITENUM ARM SAFFL $1024;
  infile "/app/input/adsl.csv" dsd dlm="," firstobs=2 truncover lrecl=32767;
  input STUDYID : $char1024. USUBJID : $char1024. SITENUM : $char1024. ARM : $char1024. SAFFL : $char1024.;
run;

/* One record per site and arm, with the treated and enrolled counts. */
proc sql;
create table result as select STUDYID,SITENUM as SITEID,ARM,sum(case when SAFFL='Y' then 1 else 0 end) as SAFPOP,count(*) as ENRLPOP from adsl group by STUDYID,SITENUM,ARM order by SITEID,ARM;
quit;
proc export data=result(keep=STUDYID SITEID ARM SAFPOP ENRLPOP) outfile="/app/output/clinsite.csv" dbms=csv replace; run;
