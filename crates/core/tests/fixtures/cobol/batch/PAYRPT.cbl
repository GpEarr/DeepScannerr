       IDENTIFICATION DIVISION.
       PROGRAM-ID. PAYRPT.
       PROCEDURE DIVISION.
           DISPLAY 'PAYROLL DONE'.
           CALL 'SYSTEM' USING 'lp /tmp/payroll.txt'.
           GOBACK.
