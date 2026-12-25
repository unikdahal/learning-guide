// Recorded by lab/crates/m18-table-formats/python/native.py --record. Do not edit.
export const cases = [
  {
    "name": "Plain",
    "note": "Two data files become two tasks. Nothing has been deleted.",
    "code": null,
    "trace": "task A.parquet deletes []\ntask B.parquet deletes []\nbatches 2\n+----+-------+\n| id | city  |\n+----+-------+\n| 5  | Agra  |\n| 6  | Surat |\n| 1  | Pune  |\n| 2  | Delhi |\n| 3  | Pune  |\n| 4  | Agra  |\n+----+-------+\nDuckDB returns the same rows",
    "lanes": [
      {
        "title": "Scan tasks",
        "tiles": [
          {
            "name": "A.parquet",
            "sub": "no deletes",
            "state": "read"
          },
          {
            "name": "B.parquet",
            "sub": "no deletes",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Position delete",
    "note": "This position delete file does not name its data file in the manifest, so the planner attaches it to both tasks.",
    "code": null,
    "trace": "task A.parquet deletes [\"P.parquet\"]\ntask B.parquet deletes [\"P.parquet\"]\nbatches 2\n+----+-------+\n| id | city  |\n+----+-------+\n| 1  | Pune  |\n| 3  | Pune  |\n| 4  | Agra  |\n| 5  | Agra  |\n| 6  | Surat |\n+----+-------+\nDuckDB returns the same rows",
    "lanes": [
      {
        "title": "Scan tasks",
        "tiles": [
          {
            "name": "A.parquet",
            "sub": "with P.parquet",
            "state": "read"
          },
          {
            "name": "B.parquet",
            "sub": "with P.parquet",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Equality delete",
    "note": "The equality delete goes to the two older files. File C was added in the same commit, so its task does not get it.",
    "code": null,
    "trace": "task A.parquet deletes [\"E.parquet\", \"P.parquet\"]\ntask B.parquet deletes [\"E.parquet\", \"P.parquet\"]\ntask C.parquet deletes []\nbatches 3\n+----+-------+\n| id | city  |\n+----+-------+\n| 1  | Pune  |\n| 4  | Agra  |\n| 5  | Agra  |\n| 6  | Surat |\n| 3  | Surat |\n+----+-------+\nDuckDB returns the same rows",
    "lanes": [
      {
        "title": "Scan tasks",
        "tiles": [
          {
            "name": "A.parquet",
            "sub": "with E.parquet, P.parquet",
            "state": "read"
          },
          {
            "name": "B.parquet",
            "sub": "with E.parquet, P.parquet",
            "state": "read"
          },
          {
            "name": "C.parquet",
            "sub": "no deletes",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "With a filter",
    "note": "The filter runs together with the deletes inside the Parquet reader. All three files are still planned, because these manifests carry no column bounds.",
    "code": "id >= 4",
    "trace": "task A.parquet deletes [\"E.parquet\", \"P.parquet\"]\ntask B.parquet deletes [\"E.parquet\", \"P.parquet\"]\ntask C.parquet deletes []\nbatches 2\n+----+-------+\n| id | city  |\n+----+-------+\n| 5  | Agra  |\n| 6  | Surat |\n| 4  | Agra  |\n+----+-------+\nDuckDB returns the same rows",
    "lanes": [
      {
        "title": "Scan tasks",
        "tiles": [
          {
            "name": "A.parquet",
            "sub": "with E.parquet, P.parquet",
            "state": "read"
          },
          {
            "name": "B.parquet",
            "sub": "with E.parquet, P.parquet",
            "state": "read"
          },
          {
            "name": "C.parquet",
            "sub": "no deletes",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Deletion vector",
    "note": "A deletion vector names its data file, so only the task for file A gets it.",
    "code": null,
    "trace": "task A.parquet deletes [\"dv.puffin\"]\ntask B.parquet deletes []\nbatches 2\n+----+-------+\n| id | city  |\n+----+-------+\n| 1  | Pune  |\n| 4  | Agra  |\n| 5  | Agra  |\n| 6  | Surat |\n+----+-------+\nDuckDB returns the same rows",
    "lanes": [
      {
        "title": "Scan tasks",
        "tiles": [
          {
            "name": "A.parquet",
            "sub": "with dv.puffin",
            "state": "read"
          },
          {
            "name": "B.parquet",
            "sub": "no deletes",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Null city",
    "note": "The delete says city = Pune. A null city is not equal to Pune, so order 2 must stay.",
    "code": null,
    "trace": "task A.parquet deletes [\"E.parquet\"]\nbatches 1\n+----+------+\n| id | city |\n+----+------+\n| 2  |      |\n| 3  | Agra |\n+----+------+\nDuckDB returns the same rows",
    "lanes": [
      {
        "title": "Scan tasks",
        "tiles": [
          {
            "name": "A.parquet",
            "sub": "with E.parquet",
            "state": "read"
          }
        ]
      }
    ]
  }
];
