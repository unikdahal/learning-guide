// Recorded by lab/crates/m18-table-formats/python/hudi_table.py --record. Do not edit.
export const cases = [
  {
    "name": "Copy-on-write: insert",
    "note": "One file group with one base file.",
    "trace": "group-1 base t1        3275 bytes  in latest slice  (new)\nrows (id, amount): [(1, 101), (2, 102), (3, 103), (4, 104)]",
    "lanes": [
      {
        "title": "Data files",
        "tiles": [
          {
            "name": "group-1 base",
            "sub": "t1, 3,275 bytes",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Copy-on-write: upsert",
    "note": "Order 2 changed, so the whole base file was written again with the same group ID and a later time.",
    "trace": "group-1 base t1        3275 bytes  older slice\ngroup-1 base t2        3314 bytes  in latest slice  (new)\nrows (id, amount): [(1, 101), (2, 202), (3, 103), (4, 104), (5, 205)]",
    "lanes": [
      {
        "title": "Data files",
        "tiles": [
          {
            "name": "group-1 base",
            "sub": "t1, 3,275 bytes",
            "state": "skipped"
          },
          {
            "name": "group-1 base",
            "sub": "t2, 3,314 bytes",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Copy-on-write: late event",
    "note": "This version of order 2 has ts = 1, older than the stored ts = 2. The ordering field keeps the newer one.",
    "trace": "group-1 base t1        3275 bytes  older slice\ngroup-1 base t2        3314 bytes  older slice\ngroup-1 base t3        3314 bytes  in latest slice  (new)\nrows (id, amount): [(1, 101), (2, 202), (3, 103), (4, 104), (5, 205)]",
    "lanes": [
      {
        "title": "Data files",
        "tiles": [
          {
            "name": "group-1 base",
            "sub": "t1, 3,275 bytes",
            "state": "skipped"
          },
          {
            "name": "group-1 base",
            "sub": "t2, 3,314 bytes",
            "state": "skipped"
          },
          {
            "name": "group-1 base",
            "sub": "t3, 3,314 bytes",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Merge-on-read: insert",
    "note": "The insert looks the same as copy-on-write: one group with one base file.",
    "trace": "group-1 base t1        3275 bytes  in latest slice  (new)\nrows (id, amount): [(1, 101), (2, 102), (3, 103), (4, 104)]",
    "lanes": [
      {
        "title": "Data files",
        "tiles": [
          {
            "name": "group-1 base",
            "sub": "t1, 3,275 bytes",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Merge-on-read: upsert",
    "note": "Order 2 went to a log file beside the base file. A reader merges the two by record key.",
    "trace": "group-1 base t1        3275 bytes  in latest slice\ngroup-1 log  t2        3852 bytes  in latest slice  (new)\ngroup-2 base t2        3203 bytes  in latest slice  (new)\nrows (id, amount): [(1, 101), (2, 202), (3, 103), (4, 104), (5, 205)]",
    "lanes": [
      {
        "title": "Data files",
        "tiles": [
          {
            "name": "group-1 base",
            "sub": "t1, 3,275 bytes",
            "state": "read"
          },
          {
            "name": "group-1 log",
            "sub": "t2, 3,852 bytes",
            "state": "read"
          },
          {
            "name": "group-2 base",
            "sub": "t2, 3,203 bytes",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Merge-on-read: late event",
    "note": "This version of order 2 has ts = 1, older than the stored ts = 2. The ordering field keeps the newer one.",
    "trace": "group-1 base t1        3275 bytes  in latest slice\ngroup-1 log  t2        3852 bytes  in latest slice\ngroup-2 base t2        3203 bytes  in latest slice\ngroup-1 log  t3        3852 bytes  in latest slice  (new)\nrows (id, amount): [(1, 101), (2, 202), (3, 103), (4, 104), (5, 205)]",
    "lanes": [
      {
        "title": "Data files",
        "tiles": [
          {
            "name": "group-1 base",
            "sub": "t1, 3,275 bytes",
            "state": "read"
          },
          {
            "name": "group-1 log",
            "sub": "t2, 3,852 bytes",
            "state": "read"
          },
          {
            "name": "group-2 base",
            "sub": "t2, 3,203 bytes",
            "state": "read"
          },
          {
            "name": "group-1 log",
            "sub": "t3, 3,852 bytes",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Merge-on-read: compaction",
    "note": "Base and logs were merged into a new base file. The older slice stays until a cleaner removes it.",
    "trace": "group-1 base t1        3275 bytes  older slice\ngroup-1 log  t2        3852 bytes  older slice\ngroup-2 base t2        3203 bytes  in latest slice\ngroup-1 log  t3        3852 bytes  older slice\ngroup-1 base t4        3300 bytes  in latest slice  (new)\nrows (id, amount): [(1, 101), (2, 202), (3, 103), (4, 104), (5, 205)]",
    "lanes": [
      {
        "title": "Data files",
        "tiles": [
          {
            "name": "group-1 base",
            "sub": "t1, 3,275 bytes",
            "state": "skipped"
          },
          {
            "name": "group-1 log",
            "sub": "t2, 3,852 bytes",
            "state": "skipped"
          },
          {
            "name": "group-2 base",
            "sub": "t2, 3,203 bytes",
            "state": "read"
          },
          {
            "name": "group-1 log",
            "sub": "t3, 3,852 bytes",
            "state": "skipped"
          },
          {
            "name": "group-1 base",
            "sub": "t4, 3,300 bytes",
            "state": "read"
          }
        ]
      }
    ]
  }
];
