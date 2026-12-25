// Recorded by lab/crates/m18-table-formats/python/partitions.py --record. Do not edit.
export const cases = [
  {
    "name": "All",
    "code": "WHERE ts >= TIMESTAMP '2026-01-01 00:00:00'",
    "note": "Two files were written under the monthly rule and three under the daily rule. One table holds both.",
    "trace": "spec 0: ts_month >= 672\nspec 1: ts_day >= 20454\nfiles read: 5 of 5\nrows returned: 18 (DuckDB: 18)",
    "lanes": [
      {
        "title": "Files written under spec 0: month(ts)",
        "tiles": [
          {
            "name": "ts_month=2026-01",
            "sub": "6 rows",
            "state": "read"
          },
          {
            "name": "ts_month=2026-02",
            "sub": "6 rows",
            "state": "read"
          }
        ]
      },
      {
        "title": "Files written under spec 1: day(ts)",
        "tiles": [
          {
            "name": "ts_day=2026-03-05",
            "sub": "2 rows",
            "state": "read"
          },
          {
            "name": "ts_day=2026-03-06",
            "sub": "2 rows",
            "state": "read"
          },
          {
            "name": "ts_day=2026-03-07",
            "sub": "2 rows",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Mar 6",
    "code": "WHERE ts >= TIMESTAMP '2026-03-06 00:00:00' and ts < TIMESTAMP '2026-03-07 00:00:00'",
    "note": "New data is split by day, so one small file answers the query.",
    "trace": "spec 0: ts_month >= 674 and ts_month <= 674\nspec 1: ts_day >= 20518 and ts_day <= 20518\nfiles read: 1 of 5\nrows returned: 2 (DuckDB: 2)",
    "lanes": [
      {
        "title": "Files written under spec 0: month(ts)",
        "tiles": [
          {
            "name": "ts_month=2026-01",
            "sub": "6 rows",
            "state": "skipped"
          },
          {
            "name": "ts_month=2026-02",
            "sub": "6 rows",
            "state": "skipped"
          }
        ]
      },
      {
        "title": "Files written under spec 1: day(ts)",
        "tiles": [
          {
            "name": "ts_day=2026-03-05",
            "sub": "2 rows",
            "state": "skipped"
          },
          {
            "name": "ts_day=2026-03-06",
            "sub": "2 rows",
            "state": "read"
          },
          {
            "name": "ts_day=2026-03-07",
            "sub": "2 rows",
            "state": "skipped"
          }
        ]
      }
    ]
  },
  {
    "name": "Feb 6",
    "code": "WHERE ts >= TIMESTAMP '2026-02-06 00:00:00' and ts < TIMESTAMP '2026-02-07 00:00:00'",
    "note": "February was written by month. The planner reads its whole file and filters the rows. Correct, but less selective.",
    "trace": "spec 0: ts_month >= 673 and ts_month <= 673\nspec 1: ts_day >= 20490 and ts_day <= 20490\nfiles read: 1 of 5\nrows returned: 2 (DuckDB: 2)",
    "lanes": [
      {
        "title": "Files written under spec 0: month(ts)",
        "tiles": [
          {
            "name": "ts_month=2026-01",
            "sub": "6 rows",
            "state": "skipped"
          },
          {
            "name": "ts_month=2026-02",
            "sub": "6 rows",
            "state": "read"
          }
        ]
      },
      {
        "title": "Files written under spec 1: day(ts)",
        "tiles": [
          {
            "name": "ts_day=2026-03-05",
            "sub": "2 rows",
            "state": "skipped"
          },
          {
            "name": "ts_day=2026-03-06",
            "sub": "2 rows",
            "state": "skipped"
          },
          {
            "name": "ts_day=2026-03-07",
            "sub": "2 rows",
            "state": "skipped"
          }
        ]
      }
    ]
  },
  {
    "name": "Since Feb 7",
    "code": "WHERE ts >= TIMESTAMP '2026-02-07 00:00:00'",
    "note": "One condition becomes two partition filters: month at or after February, and day at or after February 7.",
    "trace": "spec 0: ts_month >= 673\nspec 1: ts_day >= 20491\nfiles read: 4 of 5\nrows returned: 8 (DuckDB: 8)",
    "lanes": [
      {
        "title": "Files written under spec 0: month(ts)",
        "tiles": [
          {
            "name": "ts_month=2026-01",
            "sub": "6 rows",
            "state": "skipped"
          },
          {
            "name": "ts_month=2026-02",
            "sub": "6 rows",
            "state": "read"
          }
        ]
      },
      {
        "title": "Files written under spec 1: day(ts)",
        "tiles": [
          {
            "name": "ts_day=2026-03-05",
            "sub": "2 rows",
            "state": "read"
          },
          {
            "name": "ts_day=2026-03-06",
            "sub": "2 rows",
            "state": "read"
          },
          {
            "name": "ts_day=2026-03-07",
            "sub": "2 rows",
            "state": "read"
          }
        ]
      }
    ]
  }
];
