// Recorded by lab/crates/m18-table-formats/python/compact.py --record. Do not edit.
export const cases = [
  {
    "name": "200 small commits",
    "note": "Each commit added one file and one manifest. The data is only 100,000 rows.",
    "trace": "data files: 200, 748,530 bytes\nmanifests: 200, 873,200 bytes\nsnapshots: 200, metadata JSON: 136,480 bytes\nfiles kept for id = 42000: 1\nplan: 163.2 ms (PyIceberg), full scan: 89.0 ms (DuckDB)\non disk: 200 data files, 601 metadata files\nanswer: (100000, 49796694)",
    "lanes": [
      {
        "title": "What a full scan opens",
        "tiles": [
          {
            "name": "data files",
            "sub": "200",
            "state": "read"
          },
          {
            "name": "manifests",
            "sub": "200",
            "state": "read"
          },
          {
            "name": "snapshots kept",
            "sub": "200",
            "state": "live"
          }
        ]
      }
    ]
  },
  {
    "name": "Data rewritten",
    "note": "One data file replaces 200. The old files are still on disk, because old snapshots still point to them.",
    "trace": "data files: 1, 327,595 bytes\nmanifests: 1, 4,371 bytes\nsnapshots: 202, metadata JSON: 137,694 bytes\nfiles kept for id = 42000: 1\nplan: 1.8 ms (PyIceberg), full scan: 3.8 ms (DuckDB)\non disk: 201 data files, 606 metadata files\nanswer: (100000, 49796694)",
    "lanes": [
      {
        "title": "What a full scan opens",
        "tiles": [
          {
            "name": "data files",
            "sub": "1",
            "state": "rewritten"
          },
          {
            "name": "manifests",
            "sub": "1",
            "state": "read"
          },
          {
            "name": "snapshots kept",
            "sub": "202",
            "state": "live"
          }
        ]
      }
    ]
  },
  {
    "name": "Snapshots expired",
    "note": "The metadata file shrinks to one snapshot. PyIceberg expires metadata only, so the unreferenced files need a separate cleanup.",
    "trace": "data files: 1, 327,595 bytes\nmanifests: 1, 4,371 bytes\nsnapshots: 1, metadata JSON: 16,648 bytes\nfiles kept for id = 42000: 1\nplan: 1.8 ms (PyIceberg), full scan: 2.5 ms (DuckDB)\non disk: 201 data files, 607 metadata files\nanswer: (100000, 49796694)",
    "lanes": [
      {
        "title": "What a full scan opens",
        "tiles": [
          {
            "name": "data files",
            "sub": "1",
            "state": "live"
          },
          {
            "name": "manifests",
            "sub": "1",
            "state": "live"
          },
          {
            "name": "snapshots kept",
            "sub": "1",
            "state": "live"
          }
        ]
      }
    ]
  }
];
