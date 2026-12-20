CREATE TABLE sales AS SELECT * FROM (VALUES (1,10,7),(1,10,7),(1,10,8),(1,20,7),(1,NULL,8),(2,NULL,7),(2,NULL,NULL),(3,10,NULL)) AS t(shop,buyer,item)
SELECT shop, count(DISTINCT buyer) AS buyers FROM sales GROUP BY shop ORDER BY shop
SELECT shop, count(buyer) AS buyers FROM (SELECT shop, buyer FROM sales GROUP BY shop, buyer) AS pairs GROUP BY shop ORDER BY shop
SELECT shop, count(*) AS buyers FROM (SELECT shop, buyer FROM sales GROUP BY shop, buyer) AS pairs GROUP BY shop ORDER BY shop
SELECT shop, count(DISTINCT buyer) AS buyers, count(*) AS receipts FROM sales GROUP BY shop ORDER BY shop
SELECT shop, count(DISTINCT buyer) AS buyers, count(DISTINCT item) AS items, count(*) AS receipts FROM sales GROUP BY shop ORDER BY shop
SELECT shop, count(buyer) AS buyers, count(item) AS items, count(*) AS receipts FROM (SELECT DISTINCT shop, buyer, item FROM sales) AS triples GROUP BY shop ORDER BY shop
SELECT shop, count(DISTINCT CAST(buyer AS DOUBLE)) AS buyers, count(*) AS receipts FROM sales GROUP BY shop ORDER BY shop
