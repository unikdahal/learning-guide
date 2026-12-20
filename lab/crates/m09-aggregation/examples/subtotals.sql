CREATE TABLE sales AS SELECT * FROM (VALUES (1,2,5),(1,2,5),(1,NULL,3),(NULL,2,4),(NULL,NULL,6)) AS t(shop,aisle,units)
SELECT shop, aisle, 2 * grouping(shop) + grouping(aisle) AS mask, count(*) AS n, sum(units) AS qty FROM sales GROUP BY GROUPING SETS ((shop,aisle),(shop),()) ORDER BY mask, shop NULLS LAST, aisle NULLS LAST
SELECT shop, aisle, 2 * grouping(shop) + grouping(aisle) AS mask, count(*) AS n, sum(units) AS qty FROM sales GROUP BY ROLLUP(shop,aisle) ORDER BY mask, shop NULLS LAST, aisle NULLS LAST
SELECT shop, aisle, 2 * grouping(shop) + grouping(aisle) AS mask, count(*) AS n, sum(units) AS qty FROM sales GROUP BY ROLLUP(aisle,shop) ORDER BY mask, shop NULLS LAST, aisle NULLS LAST
SELECT shop, aisle, 2 * grouping(shop) + grouping(aisle) AS mask, count(*) AS n, sum(units) AS qty FROM sales GROUP BY CUBE(shop,aisle) ORDER BY mask, shop NULLS LAST, aisle NULLS LAST
SELECT shop, aisle, 2 * grouping(shop) + grouping(aisle) AS mask, count(*) AS n, sum(units) AS qty FROM sales WHERE units < 0 GROUP BY ROLLUP(shop,aisle) ORDER BY mask, shop NULLS LAST, aisle NULLS LAST
SELECT count(*) AS n, sum(units) AS qty FROM sales WHERE units < 0
SELECT count(*) AS n FROM (SELECT 1 AS k) t WHERE false GROUP BY ROLLUP(k)
SELECT count(*) AS n FROM (SELECT 1 AS k) t WHERE false GROUP BY k UNION ALL SELECT count(*) AS n FROM (SELECT 1 AS k) t WHERE false
