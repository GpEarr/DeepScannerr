       IDENTIFICATION DIVISION.
       PROGRAM-ID. PAYCALC.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT CUST-FILE ASSIGN TO CUSTDD.
       DATA DIVISION.
       FILE SECTION.
       FD  CUST-FILE.
       01  CUST-REC            PIC X(80).
       WORKING-STORAGE SECTION.
           COPY CUSTREC REPLACING ==:P:== BY ==WS==.
       01  WS-FLAG             PIC X.
       01  WS-AMT              PIC 9(5).
       01  WS-KIND             PIC X.
       PROCEDURE DIVISION.
       1000-MAIN.
           DISPLAY 'START'.
       2000-PROCESS.
           IF WS-FLAG = 'Y' AND WS-CUST-ID > 0
               READ CUST-FILE
               MOVE 1 TO WS-AMT
           ELSE
               EXEC SQL
                   SELECT NAME INTO :WS-NAME FROM CUSTOMERS
                    WHERE ID = :WS-CUST-ID
               END-EXEC
           END-IF
           EVALUATE WS-KIND
               WHEN 'A'
                   MOVE 2 TO WS-AMT
               WHEN 'B'
                   MOVE 3 TO WS-AMT
               WHEN OTHER
                   MOVE 4 TO WS-AMT
           END-EVALUATE.
       3000-END.
           GOBACK.
