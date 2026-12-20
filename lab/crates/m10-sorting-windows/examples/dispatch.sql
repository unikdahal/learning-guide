CREATE TABLE jobs AS SELECT * FROM (VALUES (41,2,8),(12,NULL,3),(27,2,NULL),(16,1,4),(33,2,8),(50,NULL,NULL)) AS t(job,priority,due)
SELECT job, priority, due FROM jobs ORDER BY priority ASC, job
SELECT job, priority, due FROM jobs ORDER BY priority DESC, job
SELECT job, priority, due FROM jobs ORDER BY priority DESC NULLS LAST, due ASC NULLS LAST, job ASC
SELECT job, priority, due FROM jobs ORDER BY priority DESC NULLS LAST, due ASC NULLS LAST, job DESC
SELECT job FROM jobs ORDER BY priority DESC NULLS LAST, due ASC NULLS LAST, job ASC
SELECT job, priority, due FROM jobs WHERE priority = 2 ORDER BY priority DESC NULLS LAST, due ASC NULLS LAST, job ASC
