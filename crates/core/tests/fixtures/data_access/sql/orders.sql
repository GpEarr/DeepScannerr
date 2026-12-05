CREATE PROCEDURE save_order AS
BEGIN
    INSERT INTO orders (id) VALUES (1);
    UPDATE stock SET qty = qty - 1;
    DELETE FROM carts WHERE id = 1;
END
GO
CREATE VIEW open_orders AS
SELECT * FROM orders o JOIN customers c ON c.id = o.cid
GO
CREATE TRIGGER trg_audit ON orders AFTER INSERT AS
INSERT INTO audit (id) SELECT id FROM inserted
GO
CREATE TABLE lines (id INT, order_id INT REFERENCES orders(id) ON DELETE CASCADE);
GRANT SELECT, INSERT ON orders TO app;
EXEC sp_executesql @sql;
TRUNCATE TABLE staging;
SELECT EXTRACT(YEAR FROM created) FROM history;
