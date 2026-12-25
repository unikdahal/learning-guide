// Recorded by lab/crates/m18-table-formats/python/layout.py --record. Do not edit.
export const cases = [
  {
    "name": "Arrival order",
    "note": "Every file spans nearly the whole range of both columns, so its bounds rule nothing out.",
    "trace": "files: 64\nx = 100                 planned 64, read by DuckDB 64\ny = 100                 planned 64, read by DuckDB 64\nx = 100 and y = 100     planned 64, read by DuckDB 64\nx >= 64 and x < 128     planned 64, read by DuckDB 64\ny >= 64 and y < 128     planned 64, read by DuckDB 64",
    "lanes": [
      {
        "title": "Files kept by each query",
        "tiles": [
          {
            "name": "x = 100",
            "sub": "64 of 64 files",
            "state": "read"
          },
          {
            "name": "y = 100",
            "sub": "64 of 64 files",
            "state": "read"
          },
          {
            "name": "x = 100 and y = 100",
            "sub": "64 of 64 files",
            "state": "read"
          },
          {
            "name": "x >= 64 and x < 128",
            "sub": "64 of 64 files",
            "state": "read"
          },
          {
            "name": "y >= 64 and y < 128",
            "sub": "64 of 64 files",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Sorted by x, y",
    "note": "Each file covers four values of x and every value of y. Perfect for x, useless for y alone.",
    "trace": "files: 64\nx = 100                 planned  1, read by DuckDB  1\ny = 100                 planned 64, read by DuckDB 64\nx = 100 and y = 100     planned  1, read by DuckDB  1\nx >= 64 and x < 128     planned 16, read by DuckDB 16\ny >= 64 and y < 128     planned 64, read by DuckDB 64",
    "lanes": [
      {
        "title": "Files kept by each query",
        "tiles": [
          {
            "name": "x = 100",
            "sub": "1 of 64 files",
            "state": "read"
          },
          {
            "name": "y = 100",
            "sub": "64 of 64 files",
            "state": "read"
          },
          {
            "name": "x = 100 and y = 100",
            "sub": "1 of 64 files",
            "state": "read"
          },
          {
            "name": "x >= 64 and x < 128",
            "sub": "16 of 64 files",
            "state": "read"
          },
          {
            "name": "y >= 64 and y < 128",
            "sub": "64 of 64 files",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Z-order",
    "note": "Each file is a 32 by 32 square. A filter on either column keeps 8 of 64 files.",
    "trace": "files: 64\nx = 100                 planned  8, read by DuckDB  8\ny = 100                 planned  8, read by DuckDB  8\nx = 100 and y = 100     planned  1, read by DuckDB  1\nx >= 64 and x < 128     planned 16, read by DuckDB 16\ny >= 64 and y < 128     planned 16, read by DuckDB 16",
    "lanes": [
      {
        "title": "Files kept by each query",
        "tiles": [
          {
            "name": "x = 100",
            "sub": "8 of 64 files",
            "state": "read"
          },
          {
            "name": "y = 100",
            "sub": "8 of 64 files",
            "state": "read"
          },
          {
            "name": "x = 100 and y = 100",
            "sub": "1 of 64 files",
            "state": "read"
          },
          {
            "name": "x >= 64 and x < 128",
            "sub": "16 of 64 files",
            "state": "read"
          },
          {
            "name": "y >= 64 and y < 128",
            "sub": "16 of 64 files",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Z-order, 1,000 rows",
    "note": "The same order cut into files of 1,000 rows. Files no longer line up with the squares, so some cover two distant blocks.",
    "trace": "files: 66\nx = 100                 planned 12, read by DuckDB 12\ny = 100                 planned 16, read by DuckDB 16\nx = 100 and y = 100     planned  4, read by DuckDB  4\nx >= 64 and x < 128     planned 18, read by DuckDB 18\ny >= 64 and y < 128     planned 21, read by DuckDB 21",
    "lanes": [
      {
        "title": "Files kept by each query",
        "tiles": [
          {
            "name": "x = 100",
            "sub": "12 of 66 files",
            "state": "read"
          },
          {
            "name": "y = 100",
            "sub": "16 of 66 files",
            "state": "read"
          },
          {
            "name": "x = 100 and y = 100",
            "sub": "4 of 66 files",
            "state": "read"
          },
          {
            "name": "x >= 64 and x < 128",
            "sub": "18 of 66 files",
            "state": "read"
          },
          {
            "name": "y >= 64 and y < 128",
            "sub": "21 of 66 files",
            "state": "read"
          }
        ]
      }
    ]
  }
];
