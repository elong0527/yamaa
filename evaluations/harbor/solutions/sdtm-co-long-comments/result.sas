/* opensas reference solution for the yamaa benchmark sdtm-co-long-comments.
   Reads the benchmark inputs and derives the requested output.
   Execute with the existing opensas runtime: opensas /app/output/result.sas. */

/* A quoted comment can hold commas; DSD reads it as one field. */
data co_raw;
  length STUDYID USUBJID $40 COMMENT $1000;
  infile "/app/input/co_raw.csv" dsd dlm="," firstobs=2 truncover lrecl=32767;
  input STUDYID : $char40. USUBJID : $char40. COSEQ COMMENT : $char1000.;
run;

/* A blank comment gives no record. The comment is cut into pieces of at
   most 200 characters, each ending after the last word that ends within its
   first 200 characters (a word ends where a non-blank is followed by a
   blank); the blanks at the break belong to neither piece. COVAL holds the
   first piece, COVAL1 the second and COVAL2 the third; a comment that needs
   a fourth piece stops the run. */
data result;
  set co_raw;
  length DOMAIN $2 COVAL COVAL1 COVAL2 $200 REST PIECE $1000;
  if missing(COMMENT) then delete;
  DOMAIN = 'CO';
  COVAL = '';
  COVAL1 = '';
  COVAL2 = '';
  REST = COMMENT;
  do P = 1 to 3;
    LEN = lengthn(REST);
    PIECE = '';
    if LEN > 0 then do;
      if LEN <= 200 then do;
        PIECE = REST;
        REST = '';
      end;
      else do;
        BRK = 0;
        do K = 1 to 200;
          if substr(REST, K, 1) ne ' ' and substr(REST, K + 1, 1) = ' ' then BRK = K;
        end;
        if BRK = 0 then BRK = 200;
        PIECE = substr(REST, 1, BRK);
        NXT = BRK + 1;
        SKIP = 1;
        do K = BRK + 1 to LEN;
          if SKIP = 1 and substr(REST, K, 1) = ' ' then NXT = K + 1;
          else SKIP = 0;
        end;
        if NXT > LEN then REST = '';
        else REST = substr(REST, NXT);
      end;
    end;
    if P = 1 then COVAL = PIECE;
    else if P = 2 then COVAL1 = PIECE;
    else COVAL2 = PIECE;
  end;
  if lengthn(REST) > 0 then abort return 1;
run;

proc sql;
  create table final as
  select STUDYID, DOMAIN, USUBJID, COSEQ, COVAL, COVAL1, COVAL2 from result;
quit;
proc export data=final outfile="/app/output/co.csv" dbms=csv replace; run;
