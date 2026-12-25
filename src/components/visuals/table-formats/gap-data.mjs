// Recorded by lab/crates/m18-table-formats/python/gap.py --record. Do not edit.
export const cases = [
  {
    "name": "Before",
    "note": "One finished file. Four orders worth 100.",
    "code": null,
    "trace": "files: 1\nrows: 4\nsum(amount): 100",
    "lanes": [
      {
        "title": "Files the reader lists",
        "tiles": [
          {
            "name": "day1-a.parquet",
            "sub": "4 rows",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Mid-load",
    "note": "The job has written one of its two files. A query now sees half of day 2, with no sign that anything is missing.",
    "code": null,
    "trace": "files: 2\nrows: 6\nsum(amount): 210",
    "lanes": [
      {
        "title": "Files the reader lists",
        "tiles": [
          {
            "name": "day1-a.parquet",
            "sub": "4 rows",
            "state": "read"
          },
          {
            "name": "day2-a.parquet",
            "sub": "2 rows",
            "state": "wrong"
          }
        ]
      }
    ]
  },
  {
    "name": "After retry",
    "note": "The first attempt died. Its file is still in the folder, so orders 5 and 6 count twice.",
    "code": null,
    "trace": "files: 4\nrows: 10\nsum(amount): 470",
    "lanes": [
      {
        "title": "Files the reader lists",
        "tiles": [
          {
            "name": "day1-a.parquet",
            "sub": "4 rows",
            "state": "read"
          },
          {
            "name": "day2-a.parquet",
            "sub": "2 rows",
            "state": "wrong"
          },
          {
            "name": "day2-retry-a.parquet",
            "sub": "2 rows",
            "state": "read"
          },
          {
            "name": "day2-retry-b.parquet",
            "sub": "2 rows",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Cleaned up",
    "note": "Someone found and removed the leftover file. This is the right answer.",
    "code": null,
    "trace": "files: 3\nrows: 8\nsum(amount): 360",
    "lanes": [
      {
        "title": "Files the reader lists",
        "tiles": [
          {
            "name": "day1-a.parquet",
            "sub": "4 rows",
            "state": "read"
          },
          {
            "name": "day2-retry-a.parquet",
            "sub": "2 rows",
            "state": "read"
          },
          {
            "name": "day2-retry-b.parquet",
            "sub": "2 rows",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Mid-update",
    "note": "The corrected file exists and the old one is not deleted yet. Day 1 counts twice.",
    "code": null,
    "trace": "files: 4\nrows: 12\nsum(amount): 450",
    "lanes": [
      {
        "title": "Files the reader lists",
        "tiles": [
          {
            "name": "day1-a.parquet",
            "sub": "4 rows",
            "state": "wrong"
          },
          {
            "name": "day1-fixed.parquet",
            "sub": "4 rows",
            "state": "read"
          },
          {
            "name": "day2-retry-a.parquet",
            "sub": "2 rows",
            "state": "read"
          },
          {
            "name": "day2-retry-b.parquet",
            "sub": "2 rows",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Updated",
    "note": "Both steps are done. A reader that arrived in the middle has already reported 450.",
    "code": null,
    "trace": "files: 3\nrows: 8\nsum(amount): 350",
    "lanes": [
      {
        "title": "Files the reader lists",
        "tiles": [
          {
            "name": "day1-fixed.parquet",
            "sub": "4 rows",
            "state": "read"
          },
          {
            "name": "day2-retry-a.parquet",
            "sub": "2 rows",
            "state": "read"
          },
          {
            "name": "day2-retry-b.parquet",
            "sub": "2 rows",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Table format",
    "note": "The same crash and retry in an Iceberg table. The leftover file is on disk, but no committed metadata names it, so no reader sees it.",
    "trace": "files on disk: 3\nfiles in the table: 2\ntable scan: 8 rows, sum 360\nfolder scan: 10 rows, sum 470",
    "lanes": [
      {
        "title": "Files on disk",
        "tiles": [
          {
            "name": "data file, 4 rows",
            "sub": "4 rows",
            "state": "read"
          },
          {
            "name": "data file, 4 rows",
            "sub": "4 rows",
            "state": "read"
          },
          {
            "name": "crashed-job.parquet",
            "sub": "2 rows",
            "state": "ignored"
          }
        ]
      }
    ]
  }
];
