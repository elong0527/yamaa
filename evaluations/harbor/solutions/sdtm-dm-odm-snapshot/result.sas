/* opensas reference solution for the yamaa benchmark sdtm-dm-odm-snapshot.
   Reads the benchmark inputs and derives the requested output.
   Execute with the existing opensas runtime: opensas /app/output/result.sas. */

/* One row per collected item; an item recorded as not collected has no value. */
data items;
  length StudyOID MetaDataVersionOID SubjectKey StudyEventOID
         StudyEventRepeatKey FormOID FormRepeatKey ItemGroupOID
         ItemGroupRepeatKey ItemOID Value $1024;
  infile '/app/input/odm.csv' dsd dlm=',' firstobs=2 truncover lrecl=32767;
  input StudyOID : $char1024. MetaDataVersionOID : $char1024.
        SubjectKey : $char1024. StudyEventOID : $char1024.
        StudyEventRepeatKey : $char1024. FormOID : $char1024.
        FormRepeatKey : $char1024. ItemGroupOID : $char1024.
        ItemGroupRepeatKey : $char1024. ItemOID : $char1024.
        Value : $char1024.;
run;

data dm;
  length DOMAIN $2 STUDYID USUBJID SUBJID BRTHDTC AGEU SEX $1024;
  retain BRTHDTC AGE SEX;
  set items;
  by StudyOID SubjectKey notsorted;
  if first.SubjectKey then do;
    BRTHDTC = '';
    AGE = .;
    SEX = '';
  end;
  if ItemOID = 'IT.DM.BRTHDAT' then BRTHDTC = Value;
  if ItemOID = 'IT.DM.AGE' then AGE = input(Value, best32.);
  if ItemOID = 'IT.DM.SEX' then SEX = Value;
  if last.SubjectKey then do;
    DOMAIN = 'DM';
    STUDYID = StudyOID;
    USUBJID = catx('-', StudyOID, SubjectKey);
    SUBJID = SubjectKey;
    if missing(AGE) then AGEU = '';
    else AGEU = 'YEARS';
    output;
  end;
  keep DOMAIN STUDYID USUBJID SUBJID BRTHDTC AGE AGEU SEX;
run;

proc sql;
  create table final as
    select STUDYID, DOMAIN, USUBJID, SUBJID, BRTHDTC, AGE, AGEU, SEX from dm;
quit;
proc export data=final outfile='/app/output/dm.csv' dbms=csv replace; run;
