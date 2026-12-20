"""Normalized keys and row formats for sorting. Compare DuckDB sort keys with ORDER BY.
Run from lab/: python3 crates/m10-sorting-windows/python/keys.py
"""
import duckdb

print("DuckDB", duckdb.__version__)
duckdb.sql("CREATE TABLE queue AS SELECT * FROM (VALUES (1,0,'abcdefghX'),(2,-1,'b'),(3,0,NULL),(4,0,'abcdefgh'),(5,0,''),(6,NULL,'z'),(7,0,'a'),(8,-1,'aa'),(9,0,'é')) t(id,p,tag)")
for name, order in (("Ascending", "ASC NULLS LAST"), ("Mixed", "DESC NULLS LAST"), ("Nulls", "DESC NULLS FIRST")):
    print("===", name)
    sql = f"SELECT id,p,tag FROM queue ORDER BY p ASC NULLS LAST, tag {order}"
    print(sql)
    print(duckdb.sql("EXPLAIN " + sql).fetchall()[0][1].rstrip())
    rows = duckdb.sql(sql).fetchall()
    print(rows)
    keys = duckdb.sql(f"SELECT id,create_sort_key(p,'ASC NULLS LAST',tag,'{order}') AS k FROM queue ORDER BY k").fetchall()
    assert [i for i, _ in keys] == [r[0] for r in rows]
    print("DuckDB: id | key")
    for i, key in keys:
        print(i, "|", key.hex().upper())
