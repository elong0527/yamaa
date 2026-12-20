/* opensas reference solution for the yamaa benchmark adam-adpp-period-treatment.
   Reads the benchmark inputs and derives the requested output.
   Execute with the existing opensas runtime: opensas /app/output/result.sas. */

data pp;
  length STUDYID DOMAIN USUBJID PPTESTCD PPTEST PPCAT PPSTRESU PPSPEC PPRFTDTC $1024;
  infile "/app/input/pp.csv" dsd dlm="," firstobs=2 truncover lrecl=32767;
  input STUDYID : $char1024. DOMAIN : $char1024. USUBJID : $char1024. PPSEQ PPTESTCD : $char1024.
        PPTEST : $char1024. PPCAT : $char1024. PPSTRESN PPSTRESU : $char1024. PPSPEC : $char1024.
        PPRFTDTC : $char1024.;
  ORDER=_n_;
  REFDTM=input(PPRFTDTC, e8601dt16.);
run;

data adsl;
  length STUDYID USUBJID TRT01A TRT02A $1024;
  infile "/app/input/adsl.csv" dsd dlm="," firstobs=2 truncover lrecl=32767;
  input STUDYID : $char1024. USUBJID : $char1024. TRT01A : $char1024. TRT02A : $char1024.
        AP01SDTM : e8601dt19. AP01EDTM : e8601dt19. AP02SDTM : e8601dt19. AP02EDTM : e8601dt19.;
run;

data ex;
  length STUDYID DOMAIN USUBJID EXTRT EXDOSU EXDOSFRM EXROUTE EPOCH EXSTDTC EXENDTC $1024;
  infile "/app/input/ex.csv" dsd dlm="," firstobs=2 truncover lrecl=32767;
  input STUDYID : $char1024. DOMAIN : $char1024. USUBJID : $char1024. EXSEQ EXTRT : $char1024.
        EXDOSE EXDOSU : $char1024. EXDOSFRM : $char1024. EXROUTE : $char1024. EPOCH : $char1024.
        EXSTDTC : $char1024. EXENDTC : $char1024.;
run;

/* The ADSL period whose start and end, both included, hold the reference
   date and time gives APERIOD and TRTA; the subject's dose that starts
   exactly at the reference date and time gives DOSEA and DOSEU. */
proc sql;
  create table final as
  select p.STUDYID, p.USUBJID, p.PPCAT as PARCAT1, p.PPTESTCD as PARAMCD, p.PPTEST as PARAM,
         p.PPRFTDTC,
         case when p.REFDTM between a.AP01SDTM and a.AP01EDTM then 1
              when p.REFDTM between a.AP02SDTM and a.AP02EDTM then 2 end as APERIOD,
         case when p.REFDTM between a.AP01SDTM and a.AP01EDTM then a.TRT01A
              when p.REFDTM between a.AP02SDTM and a.AP02EDTM then a.TRT02A end as TRTA,
         e.EXDOSE as DOSEA, e.EXDOSU as DOSEU, p.PPSTRESN as AVAL, p.PPSTRESU as AVALU
  from pp as p
    left join adsl as a on p.STUDYID=a.STUDYID and p.USUBJID=a.USUBJID
    left join ex as e on p.USUBJID=e.USUBJID and p.PPRFTDTC=e.EXSTDTC
  order by p.ORDER;
quit;
proc export data=final outfile="/app/output/adpp.csv" dbms=csv replace; run;
