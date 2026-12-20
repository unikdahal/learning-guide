CREATE TABLE routes AS SELECT * FROM (VALUES (1,'A'),(1,'A'),(2,'A'),(3,'B'),(4,'C')) AS t(id,zone)
CREATE TABLE parcels AS SELECT * FROM (VALUES (1,5),(1,5),(1,NULL),(2,3),(3,NULL),(9,20),(NULL,8)) AS t(route,kg)
SELECT zone, count(*) AS n, count(kg) AS known, sum(kg) AS mass FROM routes JOIN parcels ON id = route GROUP BY zone ORDER BY zone
SELECT zone, sum(copies) AS n, sum(measured) AS known, sum(subtotal) AS mass FROM routes JOIN (SELECT route, count(*) AS copies, count(kg) AS measured, sum(kg) AS subtotal FROM parcels GROUP BY route) p ON id = route GROUP BY zone ORDER BY zone
SELECT zone, count(*) AS n, count(kg) AS known, sum(kg) AS mass FROM routes LEFT JOIN parcels ON id = route GROUP BY zone ORDER BY zone
SELECT zone, sum(copies) AS n, sum(measured) AS known, sum(subtotal) AS mass FROM routes LEFT JOIN (SELECT route, count(*) AS copies, count(kg) AS measured, sum(kg) AS subtotal FROM parcels GROUP BY route) p ON id = route GROUP BY zone ORDER BY zone
SELECT zone, sum(coalesce(copies,1)) AS n, sum(coalesce(measured,0)) AS known, sum(subtotal) AS mass FROM routes LEFT JOIN (SELECT route, count(*) AS copies, count(kg) AS measured, sum(kg) AS subtotal FROM parcels GROUP BY route) p ON id = route GROUP BY zone ORDER BY zone
