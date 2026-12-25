// Recorded by lab/crates/m18-table-formats/python/updates.py --record. Do not edit.
export const cases = [
  {
    "name": "Scattered, 1 commit",
    "trace": "commits: 1, base files touched each time: 10\ncopy-on-write wrote   14,952,863 bytes; 10 data files; scan 4.4 ms\nmerge-on-read wrote        5,175 bytes; 11 data files, 1 delete files; scan 5.9 ms\nboth return (1000000, 499500100)",
    "note": "The 100 changed rows fall in all ten files, so copy-on-write rewrites the whole table to change 0.01% of it.",
    "lanes": [
      {
        "title": "Copy-on-write",
        "tiles": [
          {
            "name": "written",
            "sub": "14.95 MB",
            "state": "rewritten"
          },
          {
            "name": "scan",
            "sub": "10 files, 4.4 ms",
            "state": "read"
          }
        ]
      },
      {
        "title": "Merge-on-read",
        "tiles": [
          {
            "name": "written",
            "sub": "0.005 MB",
            "state": "new"
          },
          {
            "name": "scan",
            "sub": "12 files, 5.9 ms",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Scattered, 10 commits",
    "trace": "commits: 10, base files touched each time: 10\ncopy-on-write wrote  149,580,543 bytes; 10 data files; scan 4.5 ms\nmerge-on-read wrote       51,816 bytes; 20 data files, 10 delete files; scan 7.2 ms\nboth return (1000000, 499501000)",
    "note": "Ten commits later, copy-on-write has written the table ten times over. Merge-on-read wrote little, and a scan now opens 20 data files and 10 delete files.",
    "lanes": [
      {
        "title": "Copy-on-write",
        "tiles": [
          {
            "name": "written",
            "sub": "149.58 MB",
            "state": "rewritten"
          },
          {
            "name": "scan",
            "sub": "10 files, 4.5 ms",
            "state": "read"
          }
        ]
      },
      {
        "title": "Merge-on-read",
        "tiles": [
          {
            "name": "written",
            "sub": "0.052 MB",
            "state": "new"
          },
          {
            "name": "scan",
            "sub": "30 files, 7.2 ms",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Clustered, 1 commit",
    "trace": "commits: 1, base files touched each time: 1\ncopy-on-write wrote    1,496,231 bytes; 10 data files; scan 4.4 ms\nmerge-on-read wrote        5,088 bytes; 11 data files, 1 delete files; scan 5.6 ms\nboth return (1000000, 499500100)",
    "note": "The same 100 changes sit in one file. Copy-on-write now rewrites a tenth of the table.",
    "lanes": [
      {
        "title": "Copy-on-write",
        "tiles": [
          {
            "name": "written",
            "sub": "1.50 MB",
            "state": "rewritten"
          },
          {
            "name": "scan",
            "sub": "10 files, 4.4 ms",
            "state": "read"
          }
        ]
      },
      {
        "title": "Merge-on-read",
        "tiles": [
          {
            "name": "written",
            "sub": "0.005 MB",
            "state": "new"
          },
          {
            "name": "scan",
            "sub": "12 files, 5.6 ms",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Clustered, 10 commits",
    "trace": "commits: 10, base files touched each time: 1\ncopy-on-write wrote   14,998,828 bytes; 10 data files; scan 4.5 ms\nmerge-on-read wrote       50,913 bytes; 20 data files, 10 delete files; scan 6.7 ms\nboth return (1000000, 499501000)",
    "note": "Clustering cuts the copy-on-write cost by ten. Merge-on-read writes the same small amount either way.",
    "lanes": [
      {
        "title": "Copy-on-write",
        "tiles": [
          {
            "name": "written",
            "sub": "15.00 MB",
            "state": "rewritten"
          },
          {
            "name": "scan",
            "sub": "10 files, 4.5 ms",
            "state": "read"
          }
        ]
      },
      {
        "title": "Merge-on-read",
        "tiles": [
          {
            "name": "written",
            "sub": "0.051 MB",
            "state": "new"
          },
          {
            "name": "scan",
            "sub": "30 files, 6.7 ms",
            "state": "read"
          }
        ]
      }
    ]
  }
];
