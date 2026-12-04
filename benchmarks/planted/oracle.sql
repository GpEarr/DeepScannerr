-- Planted external calls: SQL (Oracle).
CREATE DATABASE LINK legacy_link CONNECT TO report IDENTIFIED BY VALUES ':1' USING 'legacy.example.com:1521/ORDERS'; -- EXPECT database
SELECT id, total FROM orders@legacy_link WHERE total > 100; -- EXPECT database
BEGIN
  :body := UTL_HTTP.REQUEST('https://api.example.com/orders'); -- EXPECT http
  UTL_MAIL.SEND(sender => 'orders@example.com', recipients => 'ops@example.com', subject => 'Orders export'); -- EXPECT mail
  :connection := UTL_TCP.OPEN_CONNECTION(remote_host => 'cache.example.com', remote_port => 6379); -- EXPECT socket
END;
/

-- Nothing below talks to anything outside the program.
SELECT id, total FROM orders WHERE total > 100;
