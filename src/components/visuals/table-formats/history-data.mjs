// Recorded by lab/crates/m18-table-formats/python/history.py --record. Do not edit.
export const cases = [
  {
    "name": "Version 1",
    "note": "The first version. One data file holds orders 1 to 4.",
    "trace": "commit: append ids 1-4\noperation: append\nsequence number: 1\nids: [1, 2, 3, 4]",
    "lanes": [
      {
        "title": "Data files",
        "tiles": [
          {
            "name": "data-1",
            "sub": "4 rows",
            "state": "read"
          },
          {
            "name": "data-2",
            "sub": "4 rows",
            "state": "skipped"
          },
          {
            "name": "data-3",
            "sub": "3 rows",
            "state": "skipped"
          },
          {
            "name": "data-4",
            "sub": "2 rows",
            "state": "skipped"
          }
        ]
      }
    ]
  },
  {
    "name": "Version 2",
    "note": "The second append adds a file. The first file is shared by both versions.",
    "trace": "commit: append ids 5-8\noperation: append\nsequence number: 2\nids: [1, 2, 3, 4, 5, 6, 7, 8]",
    "lanes": [
      {
        "title": "Data files",
        "tiles": [
          {
            "name": "data-1",
            "sub": "4 rows",
            "state": "read"
          },
          {
            "name": "data-2",
            "sub": "4 rows",
            "state": "read"
          },
          {
            "name": "data-3",
            "sub": "3 rows",
            "state": "skipped"
          },
          {
            "name": "data-4",
            "sub": "2 rows",
            "state": "skipped"
          }
        ]
      }
    ]
  },
  {
    "name": "Version 3",
    "note": "Order 2 is gone. PyIceberg rewrote its file without that row, so data-1 leaves this version and data-3 joins it.",
    "trace": "commit: delete id 2\noperation: overwrite\nsequence number: 3\nids: [1, 3, 4, 5, 6, 7, 8]",
    "lanes": [
      {
        "title": "Data files",
        "tiles": [
          {
            "name": "data-1",
            "sub": "4 rows",
            "state": "skipped"
          },
          {
            "name": "data-2",
            "sub": "4 rows",
            "state": "read"
          },
          {
            "name": "data-3",
            "sub": "3 rows",
            "state": "read"
          },
          {
            "name": "data-4",
            "sub": "2 rows",
            "state": "skipped"
          }
        ]
      }
    ]
  },
  {
    "name": "Version 4",
    "note": "The current version. It no longer lists data-1, but data-1 is still on disk because older versions use it.",
    "trace": "commit: append ids 9-10\noperation: append\nsequence number: 4\nids: [1, 3, 4, 5, 6, 7, 8, 9, 10]",
    "lanes": [
      {
        "title": "Data files",
        "tiles": [
          {
            "name": "data-1",
            "sub": "4 rows",
            "state": "skipped"
          },
          {
            "name": "data-2",
            "sub": "4 rows",
            "state": "read"
          },
          {
            "name": "data-3",
            "sub": "3 rows",
            "state": "read"
          },
          {
            "name": "data-4",
            "sub": "2 rows",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "After expiry",
    "note": "Versions 1 to 3 are gone from the metadata. No snapshot needs data-1 any more, so a cleanup job may delete it.",
    "trace": "snapshots in metadata: 1\ndata files on disk: 4\ndata files the table uses: 3\ndata-1: no snapshot needs it\ndata-2: in use\ndata-3: in use\ndata-4: in use",
    "lanes": [
      {
        "title": "Data files",
        "tiles": [
          {
            "name": "data-1",
            "sub": "4 rows",
            "state": "expired"
          },
          {
            "name": "data-2",
            "sub": "4 rows",
            "state": "live"
          },
          {
            "name": "data-3",
            "sub": "3 rows",
            "state": "live"
          },
          {
            "name": "data-4",
            "sub": "2 rows",
            "state": "live"
          }
        ]
      }
    ]
  }
];
