// Recorded by lab/crates/m18-table-formats/python/prune.py --record. Do not edit.
export const cases = [
  {
    "name": "One day",
    "code": "WHERE ts >= TIMESTAMP '2026-03-05 00:00:00' and ts < TIMESTAMP '2026-03-06 00:00:00'",
    "note": "The day is the partition key. Two manifests cover March 4 to 6, and one file in each is for March 5.",
    "trace": "partition filter: ts_day >= 20517 and ts_day <= 20517\nmanifests in the list:     8\nmanifests opened:          2\nfile entries examined:     6\nkept by partition value:   2\nkept by column bounds:     2\nrows returned:             8\nDuckDB files read:         2",
    "lanes": [
      {
        "title": "Manifests",
        "tiles": [
          {
            "name": "manifest-1",
            "sub": "March 1 to 3, keeps 0 of 3 files",
            "state": "skipped"
          },
          {
            "name": "manifest-2",
            "sub": "March 1 to 3, keeps 0 of 3 files",
            "state": "skipped"
          },
          {
            "name": "manifest-3",
            "sub": "March 4 to 6, keeps 1 of 3 files",
            "state": "read"
          },
          {
            "name": "manifest-4",
            "sub": "March 4 to 6, keeps 1 of 3 files",
            "state": "read"
          },
          {
            "name": "manifest-5",
            "sub": "March 7 to 9, keeps 0 of 3 files",
            "state": "skipped"
          },
          {
            "name": "manifest-6",
            "sub": "March 7 to 9, keeps 0 of 3 files",
            "state": "skipped"
          },
          {
            "name": "manifest-7",
            "sub": "March 10 to 12, keeps 0 of 3 files",
            "state": "skipped"
          },
          {
            "name": "manifest-8",
            "sub": "March 10 to 12, keeps 0 of 3 files",
            "state": "skipped"
          }
        ]
      }
    ]
  },
  {
    "name": "Day and amount",
    "code": "WHERE ts >= TIMESTAMP '2026-03-05 00:00:00' and ts < TIMESTAMP '2026-03-06 00:00:00' and amount >= 150",
    "note": "The first two stages match the case before. Column bounds then drop the file of small amounts.",
    "trace": "partition filter: ts_day >= 20517 and ts_day <= 20517\nmanifests in the list:     8\nmanifests opened:          2\nfile entries examined:     6\nkept by partition value:   2\nkept by column bounds:     1\nrows returned:             2\nDuckDB files read:         1",
    "lanes": [
      {
        "title": "Manifests",
        "tiles": [
          {
            "name": "manifest-1",
            "sub": "March 1 to 3, keeps 0 of 3 files",
            "state": "skipped"
          },
          {
            "name": "manifest-2",
            "sub": "March 1 to 3, keeps 0 of 3 files",
            "state": "skipped"
          },
          {
            "name": "manifest-3",
            "sub": "March 4 to 6, keeps 0 of 3 files",
            "state": "read"
          },
          {
            "name": "manifest-4",
            "sub": "March 4 to 6, keeps 1 of 3 files",
            "state": "read"
          },
          {
            "name": "manifest-5",
            "sub": "March 7 to 9, keeps 0 of 3 files",
            "state": "skipped"
          },
          {
            "name": "manifest-6",
            "sub": "March 7 to 9, keeps 0 of 3 files",
            "state": "skipped"
          },
          {
            "name": "manifest-7",
            "sub": "March 10 to 12, keeps 0 of 3 files",
            "state": "skipped"
          },
          {
            "name": "manifest-8",
            "sub": "March 10 to 12, keeps 0 of 3 files",
            "state": "skipped"
          }
        ]
      }
    ]
  },
  {
    "name": "Afternoon",
    "code": "WHERE ts >= TIMESTAMP '2026-03-05 18:00:00' and ts < TIMESTAMP '2026-03-06 00:00:00'",
    "note": "The partition only knows the day. Column bounds on ts show that no file has a row that late, so nothing is read.",
    "trace": "partition filter: ts_day >= 20517 and ts_day <= 20517\nmanifests in the list:     8\nmanifests opened:          2\nfile entries examined:     6\nkept by partition value:   2\nkept by column bounds:     0\nrows returned:             0\nDuckDB files read:         0",
    "lanes": [
      {
        "title": "Manifests",
        "tiles": [
          {
            "name": "manifest-1",
            "sub": "March 1 to 3, keeps 0 of 3 files",
            "state": "skipped"
          },
          {
            "name": "manifest-2",
            "sub": "March 1 to 3, keeps 0 of 3 files",
            "state": "skipped"
          },
          {
            "name": "manifest-3",
            "sub": "March 4 to 6, keeps 0 of 3 files",
            "state": "read"
          },
          {
            "name": "manifest-4",
            "sub": "March 4 to 6, keeps 0 of 3 files",
            "state": "read"
          },
          {
            "name": "manifest-5",
            "sub": "March 7 to 9, keeps 0 of 3 files",
            "state": "skipped"
          },
          {
            "name": "manifest-6",
            "sub": "March 7 to 9, keeps 0 of 3 files",
            "state": "skipped"
          },
          {
            "name": "manifest-7",
            "sub": "March 10 to 12, keeps 0 of 3 files",
            "state": "skipped"
          },
          {
            "name": "manifest-8",
            "sub": "March 10 to 12, keeps 0 of 3 files",
            "state": "skipped"
          }
        ]
      }
    ]
  },
  {
    "name": "Amount only",
    "code": "WHERE amount >= 150",
    "note": "No partition field mentions amount, so every manifest is opened. Column bounds still remove half of the files.",
    "trace": "partition filter: true (nothing to check)\nmanifests in the list:     8\nmanifests opened:          8\nfile entries examined:     24\nkept by partition value:   24\nkept by column bounds:     12\nrows returned:             24\nDuckDB files read:         12",
    "lanes": [
      {
        "title": "Manifests",
        "tiles": [
          {
            "name": "manifest-1",
            "sub": "March 1 to 3, keeps 0 of 3 files",
            "state": "read"
          },
          {
            "name": "manifest-2",
            "sub": "March 1 to 3, keeps 3 of 3 files",
            "state": "read"
          },
          {
            "name": "manifest-3",
            "sub": "March 4 to 6, keeps 0 of 3 files",
            "state": "read"
          },
          {
            "name": "manifest-4",
            "sub": "March 4 to 6, keeps 3 of 3 files",
            "state": "read"
          },
          {
            "name": "manifest-5",
            "sub": "March 7 to 9, keeps 0 of 3 files",
            "state": "read"
          },
          {
            "name": "manifest-6",
            "sub": "March 7 to 9, keeps 3 of 3 files",
            "state": "read"
          },
          {
            "name": "manifest-7",
            "sub": "March 10 to 12, keeps 0 of 3 files",
            "state": "read"
          },
          {
            "name": "manifest-8",
            "sub": "March 10 to 12, keeps 3 of 3 files",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "City only",
    "code": "WHERE city = 'Pune'",
    "note": "Every file holds several cities, and Pune falls between the lowest and highest in each. Nothing can be skipped.",
    "trace": "partition filter: true (nothing to check)\nmanifests in the list:     8\nmanifests opened:          8\nfile entries examined:     24\nkept by partition value:   24\nkept by column bounds:     24\nrows returned:             24\nDuckDB files read:         24",
    "lanes": [
      {
        "title": "Manifests",
        "tiles": [
          {
            "name": "manifest-1",
            "sub": "March 1 to 3, keeps 3 of 3 files",
            "state": "read"
          },
          {
            "name": "manifest-2",
            "sub": "March 1 to 3, keeps 3 of 3 files",
            "state": "read"
          },
          {
            "name": "manifest-3",
            "sub": "March 4 to 6, keeps 3 of 3 files",
            "state": "read"
          },
          {
            "name": "manifest-4",
            "sub": "March 4 to 6, keeps 3 of 3 files",
            "state": "read"
          },
          {
            "name": "manifest-5",
            "sub": "March 7 to 9, keeps 3 of 3 files",
            "state": "read"
          },
          {
            "name": "manifest-6",
            "sub": "March 7 to 9, keeps 3 of 3 files",
            "state": "read"
          },
          {
            "name": "manifest-7",
            "sub": "March 10 to 12, keeps 3 of 3 files",
            "state": "read"
          },
          {
            "name": "manifest-8",
            "sub": "March 10 to 12, keeps 3 of 3 files",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Next month",
    "code": "WHERE ts >= TIMESTAMP '2026-04-01 00:00:00'",
    "note": "The manifest list alone answers this one. No manifest is opened.",
    "trace": "partition filter: ts_day >= 20544\nmanifests in the list:     8\nmanifests opened:          0\nfile entries examined:     0\nkept by partition value:   0\nkept by column bounds:     0\nrows returned:             0\nDuckDB files read:         0",
    "lanes": [
      {
        "title": "Manifests",
        "tiles": [
          {
            "name": "manifest-1",
            "sub": "March 1 to 3, keeps 0 of 3 files",
            "state": "skipped"
          },
          {
            "name": "manifest-2",
            "sub": "March 1 to 3, keeps 0 of 3 files",
            "state": "skipped"
          },
          {
            "name": "manifest-3",
            "sub": "March 4 to 6, keeps 0 of 3 files",
            "state": "skipped"
          },
          {
            "name": "manifest-4",
            "sub": "March 4 to 6, keeps 0 of 3 files",
            "state": "skipped"
          },
          {
            "name": "manifest-5",
            "sub": "March 7 to 9, keeps 0 of 3 files",
            "state": "skipped"
          },
          {
            "name": "manifest-6",
            "sub": "March 7 to 9, keeps 0 of 3 files",
            "state": "skipped"
          },
          {
            "name": "manifest-7",
            "sub": "March 10 to 12, keeps 0 of 3 files",
            "state": "skipped"
          },
          {
            "name": "manifest-8",
            "sub": "March 10 to 12, keeps 0 of 3 files",
            "state": "skipped"
          }
        ]
      }
    ]
  }
];
