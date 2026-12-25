// Recorded by lab/crates/m18-table-formats/python/vectors.py --record. Do not edit.
export const cases = [
  {
    "name": "1 row",
    "note": "One deleted row. Most of the Parquet file is schema and footer. The blob is nearly all header too.",
    "trace": "deleted rows: 1 of 1,000,000\nposition delete file: 1,149 bytes\n  the same with delta-encoded positions: 1,111 bytes\ndeletion vector blob: 42 bytes\nroaring containers: 1 list\nload into a mask: 0.52 ms from Parquet, 0.02 ms from the blob",
    "lanes": [
      {
        "title": "The same deletes, stored two ways",
        "tiles": [
          {
            "name": "position delete file",
            "sub": "1,149 bytes",
            "state": "read"
          },
          {
            "name": "deletion vector",
            "sub": "42 bytes",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "100 random",
    "note": "Each 65,536-row block that has deletes stores them as a short sorted list.",
    "trace": "deleted rows: 100 of 1,000,000\nposition delete file: 1,635 bytes\n  the same with delta-encoded positions: 1,353 bytes\ndeletion vector blob: 360 bytes\nroaring containers: 16 list\nload into a mask: 0.52 ms from Parquet, 0.02 ms from the blob",
    "lanes": [
      {
        "title": "The same deletes, stored two ways",
        "tiles": [
          {
            "name": "position delete file",
            "sub": "1,635 bytes",
            "state": "read"
          },
          {
            "name": "deletion vector",
            "sub": "360 bytes",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "10,000 random",
    "note": "Still sorted lists: two bytes for each position, plus a few bytes for each block.",
    "trace": "deleted rows: 10,000 of 1,000,000\nposition delete file: 34,248 bytes\n  the same with delta-encoded positions: 12,509 bytes\ndeletion vector blob: 20,160 bytes\nroaring containers: 16 list\nload into a mask: 0.70 ms from Parquet, 0.04 ms from the blob",
    "lanes": [
      {
        "title": "The same deletes, stored two ways",
        "tiles": [
          {
            "name": "position delete file",
            "sub": "34,248 bytes",
            "state": "read"
          },
          {
            "name": "deletion vector",
            "sub": "20,160 bytes",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "300,000 random",
    "note": "Lists would now cost more than plain bits, so each block becomes an 8 KB bitmap. The size stops growing.",
    "trace": "deleted rows: 300,000 of 1,000,000\nposition delete file: 576,292 bytes\n  the same with delta-encoded positions: 128,149 bytes\ndeletion vector blob: 131,232 bytes\nroaring containers: 16 bitmap\nload into a mask: 4.48 ms from Parquet, 0.59 ms from the blob",
    "lanes": [
      {
        "title": "The same deletes, stored two ways",
        "tiles": [
          {
            "name": "position delete file",
            "sub": "576,292 bytes",
            "state": "read"
          },
          {
            "name": "deletion vector",
            "sub": "131,232 bytes",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "300,000 in a row",
    "note": "A run stores only its start and length. This is what deleting one sorted range looks like.",
    "trace": "deleted rows: 300,000 of 1,000,000\nposition delete file: 568,494 bytes\n  the same with delta-encoded positions: 5,603 bytes\ndeletion vector blob: 99 bytes\nroaring containers: 5 run\nload into a mask: 4.48 ms from Parquet, 0.54 ms from the blob",
    "lanes": [
      {
        "title": "The same deletes, stored two ways",
        "tiles": [
          {
            "name": "position delete file",
            "sub": "568,494 bytes",
            "state": "read"
          },
          {
            "name": "deletion vector",
            "sub": "99 bytes",
            "state": "read"
          }
        ]
      }
    ]
  }
];
