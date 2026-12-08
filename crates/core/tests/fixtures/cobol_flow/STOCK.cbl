       IDENTIFICATION DIVISION.
       PROGRAM-ID. STOCK.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  WS-EOF          PIC X VALUE 'N'.
       01  WS-KIND         PIC X.
       01  WS-PASSWORD     PIC X(8).
       01  WS-COUNT        PIC 9(4).
       01  WS-PRICER       PIC X(8).
       PROCEDURE DIVISION.
       DECLARATIVES.
       FILE-ERRORS SECTION.
           USE AFTER ERROR PROCEDURE ON STOCK-FILE.
       LOG-ERROR.
           CALL 'ERRLOG'.
       END DECLARATIVES.
       MAIN-PARA.
           OPEN INPUT STOCK-FILE
           PERFORM READ-NEXT
           PERFORM UNTIL WS-EOF = 'Y'
               EVALUATE WS-KIND
                   WHEN 'A'
                   WHEN 'B'
                       PERFORM PRICE-ITEM
                   WHEN 'X'
                       EXIT PERFORM CYCLE
                   WHEN OTHER
                       CALL 'REJECT' USING STOCK-RECORD
                           ON EXCEPTION
                               DISPLAY 'NO REJECT PROGRAM'
                               EXIT PERFORM
                       END-CALL
               END-EVALUATE
               PERFORM READ-NEXT
           END-PERFORM
           IF WS-PASSWORD = 'hunter2'
                   AND (WS-COUNT > 10 OR WS-KIND = 'Z')
               PERFORM CHECK-STOCK VARYING WS-COUNT FROM 1 BY 1
                   UNTIL WS-COUNT > 5
           END-IF
           PERFORM FINISH.
           DISPLAY 'NEVER HERE'.
       READ-NEXT.
           READ STOCK-FILE
               AT END
                   MOVE 'Y' TO WS-EOF
               NOT AT END
                   ADD 1 TO WS-COUNT
                       ON SIZE ERROR PERFORM FINISH
                   END-ADD
           END-READ.
       PRICE-ITEM.
           CALL WS-PRICER USING STOCK-RECORD.
           IF WS-COUNT > 100 GO TO FINISH.
           EXEC SQL UPDATE STOCK SET PRICE = :WS-PRICE END-EXEC.
       CHECK-STOCK.
           SEARCH STOCK-TABLE
               AT END DISPLAY 'NOT FOUND'
               WHEN STOCK-ID(STOCK-IDX) = WS-COUNT
                   PERFORM PRICE-ITEM
           END-SEARCH.
       FINISH.
           CLOSE STOCK-FILE
           STOP RUN.
