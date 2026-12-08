       IDENTIFICATION DIVISION.
       PROGRAM-ID. PURGE.
      * Run by hand at the end of the year: nothing in here starts it.
       PROCEDURE DIVISION.
       MAIN-PARA.
           EXEC SQL DELETE FROM PAYLOG WHERE PAY_YEAR < :WS-YEAR END-EXEC.
           GOBACK.
