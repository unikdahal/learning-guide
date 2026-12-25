// Recorded by lab/crates/m18-table-formats/python/tree.py --record. Do not edit.
export const cases = [
  {
    "name": "Create",
    "note": "An empty table is one JSON file and a row in the catalog that names it.",
    "lanes": [
      {
        "title": "Table metadata (JSON)",
        "tiles": [
          {
            "name": "metadata-1",
            "sub": "743 bytes, current",
            "state": "new"
          }
        ]
      }
    ],
    "trace": "metadata-1    743 bytes  new        current"
  },
  {
    "name": "Append 1",
    "note": "One append writes one file at every level, from the bottom up.",
    "lanes": [
      {
        "title": "Table metadata (JSON)",
        "tiles": [
          {
            "name": "metadata-1",
            "sub": "743 bytes, older version",
            "state": "unchanged"
          },
          {
            "name": "metadata-2",
            "sub": "1,543 bytes, current",
            "state": "new"
          }
        ]
      },
      {
        "title": "Manifest lists (Avro)",
        "tiles": [
          {
            "name": "list-1",
            "sub": "1,782 bytes, current",
            "state": "new"
          }
        ]
      },
      {
        "title": "Manifests (Avro)",
        "tiles": [
          {
            "name": "manifest-1",
            "sub": "4,359 bytes, current",
            "state": "new"
          }
        ]
      },
      {
        "title": "Data files (Parquet)",
        "tiles": [
          {
            "name": "data-1",
            "sub": "1,309 bytes, current",
            "state": "new"
          }
        ]
      }
    ],
    "trace": "metadata-1    743 bytes  unchanged  older version\nmetadata-2   1543 bytes  new        current\nlist-1       1782 bytes  new        current\nmanifest-1   4359 bytes  new        current\ndata-1       1309 bytes  new        current"
  },
  {
    "name": "Append 2",
    "note": "Four new files again. Manifest 1 and data 1 are reused by the new manifest list.",
    "lanes": [
      {
        "title": "Table metadata (JSON)",
        "tiles": [
          {
            "name": "metadata-1",
            "sub": "743 bytes, older version",
            "state": "unchanged"
          },
          {
            "name": "metadata-2",
            "sub": "1,543 bytes, older version",
            "state": "unchanged"
          },
          {
            "name": "metadata-3",
            "sub": "2,282 bytes, current",
            "state": "new"
          }
        ]
      },
      {
        "title": "Manifest lists (Avro)",
        "tiles": [
          {
            "name": "list-1",
            "sub": "1,782 bytes, older version",
            "state": "unchanged"
          },
          {
            "name": "list-2",
            "sub": "1,852 bytes, current",
            "state": "new"
          }
        ]
      },
      {
        "title": "Manifests (Avro)",
        "tiles": [
          {
            "name": "manifest-1",
            "sub": "4,359 bytes, current",
            "state": "unchanged"
          },
          {
            "name": "manifest-2",
            "sub": "4,358 bytes, current",
            "state": "new"
          }
        ]
      },
      {
        "title": "Data files (Parquet)",
        "tiles": [
          {
            "name": "data-1",
            "sub": "1,309 bytes, current",
            "state": "unchanged"
          },
          {
            "name": "data-2",
            "sub": "1,309 bytes, current",
            "state": "new"
          }
        ]
      }
    ],
    "trace": "metadata-1    743 bytes  unchanged  older version\nmetadata-2   1543 bytes  unchanged  older version\nmetadata-3   2282 bytes  new        current\nlist-1       1782 bytes  unchanged  older version\nlist-2       1852 bytes  new        current\nmanifest-1   4359 bytes  unchanged  current\nmanifest-2   4358 bytes  new        current\ndata-1       1309 bytes  unchanged  current\ndata-2       1309 bytes  new        current"
  },
  {
    "name": "Append 3",
    "note": "The commit still writes four files. Everything older stays exactly as it was.",
    "lanes": [
      {
        "title": "Table metadata (JSON)",
        "tiles": [
          {
            "name": "metadata-1",
            "sub": "743 bytes, older version",
            "state": "unchanged"
          },
          {
            "name": "metadata-2",
            "sub": "1,543 bytes, older version",
            "state": "unchanged"
          },
          {
            "name": "metadata-3",
            "sub": "2,282 bytes, older version",
            "state": "unchanged"
          },
          {
            "name": "metadata-4",
            "sub": "3,027 bytes, current",
            "state": "new"
          }
        ]
      },
      {
        "title": "Manifest lists (Avro)",
        "tiles": [
          {
            "name": "list-1",
            "sub": "1,782 bytes, older version",
            "state": "unchanged"
          },
          {
            "name": "list-2",
            "sub": "1,852 bytes, older version",
            "state": "unchanged"
          },
          {
            "name": "list-3",
            "sub": "1,901 bytes, current",
            "state": "new"
          }
        ]
      },
      {
        "title": "Manifests (Avro)",
        "tiles": [
          {
            "name": "manifest-1",
            "sub": "4,359 bytes, current",
            "state": "unchanged"
          },
          {
            "name": "manifest-2",
            "sub": "4,358 bytes, current",
            "state": "unchanged"
          },
          {
            "name": "manifest-3",
            "sub": "4,353 bytes, current",
            "state": "new"
          }
        ]
      },
      {
        "title": "Data files (Parquet)",
        "tiles": [
          {
            "name": "data-1",
            "sub": "1,309 bytes, current",
            "state": "unchanged"
          },
          {
            "name": "data-2",
            "sub": "1,309 bytes, current",
            "state": "unchanged"
          },
          {
            "name": "data-3",
            "sub": "1,306 bytes, current",
            "state": "new"
          }
        ]
      }
    ],
    "trace": "metadata-1    743 bytes  unchanged  older version\nmetadata-2   1543 bytes  unchanged  older version\nmetadata-3   2282 bytes  unchanged  older version\nmetadata-4   3027 bytes  new        current\nlist-1       1782 bytes  unchanged  older version\nlist-2       1852 bytes  unchanged  older version\nlist-3       1901 bytes  new        current\nmanifest-1   4359 bytes  unchanged  current\nmanifest-2   4358 bytes  unchanged  current\nmanifest-3   4353 bytes  new        current\ndata-1       1309 bytes  unchanged  current\ndata-2       1309 bytes  unchanged  current\ndata-3       1306 bytes  new        current"
  }
];
