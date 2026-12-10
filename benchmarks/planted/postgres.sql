-- Planted external calls: SQL (PostgreSQL).
CREATE EXTENSION IF NOT EXISTS postgres_fdw; -- ALLOW
CREATE SERVER legacy FOREIGN DATA WRAPPER postgres_fdw OPTIONS (host 'legacy.example.com', dbname 'orders'); -- EXPECT database
SELECT * FROM dblink('host=legacy.example.com dbname=orders', 'SELECT id FROM orders') AS remote(id integer); -- EXPECT database
COPY orders TO PROGRAM 'gzip > /srv/exports/orders.csv.gz'; -- EXPECT process
COPY orders FROM '/srv/imports/orders.csv' WITH (FORMAT csv); -- EXPECT file_transfer

-- Nothing below talks to anything outside the program.
SELECT id, total FROM orders WHERE total > 100;
ALTER FUNCTION dblink_connect_u(text) OWNER TO orders_admin;
CREATE SERVER files FOREIGN DATA WRAPPER file_fdw;
CREATE FOREIGN TABLE imported_words (word text) SERVER files OPTIONS (filename '/srv/imports/words.txt');
CREATE SUBSCRIPTION offline CONNECTION 'host=replica.example.com dbname=orders' PUBLICATION orders WITH (connect = false);
