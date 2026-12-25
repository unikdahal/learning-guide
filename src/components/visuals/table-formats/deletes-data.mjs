// Recorded by lab/crates/m18-table-formats/python/deletes.py --record. Do not edit.
export const cases = [
  {
    "name": "Commit 1",
    "note": "One data file with four rows. Rows are numbered from 0, so order 2 is row 1.",
    "lanes": [
      {
        "title": "Data files",
        "tiles": [
          {
            "name": "A",
            "sub": "seq 1; ids 1, 2, 3, 4",
            "state": "live"
          }
        ]
      }
    ],
    "trace": "seq file    kind              contents\n1   A       data              ids 1, 2, 3, 4\n\nDuckDB 2.0.0: (1, Pune), (2, Delhi), (3, Pune), (4, Agra)\nPyIceberg 0.12.0: same rows"
  },
  {
    "name": "Commit 2",
    "note": "A position delete names file A and row 1. File A itself has not changed.",
    "lanes": [
      {
        "title": "Data files",
        "tiles": [
          {
            "name": "A",
            "sub": "seq 1; ids 1, 2, 3, 4",
            "state": "live"
          }
        ]
      },
      {
        "title": "Delete files",
        "tiles": [
          {
            "name": "P",
            "sub": "seq 2; A row 1",
            "state": "applies"
          }
        ]
      }
    ],
    "trace": "seq file    kind              contents\n1   A       data              ids 1, 2, 3, 4\n2   P       position deletes  A row 1\n\nDuckDB 2.0.0: (1, Pune), (3, Pune), (4, Agra)\nPyIceberg 0.12.0: same rows"
  },
  {
    "name": "Commit 3",
    "note": "Order 3 moves to Surat. The equality delete has sequence 3, so it removes id 3 from file A (sequence 1) but not from file B, which is just as new.",
    "lanes": [
      {
        "title": "Data files",
        "tiles": [
          {
            "name": "A",
            "sub": "seq 1; ids 1, 2, 3, 4",
            "state": "live"
          },
          {
            "name": "B",
            "sub": "seq 3; ids 3",
            "state": "live"
          }
        ]
      },
      {
        "title": "Delete files",
        "tiles": [
          {
            "name": "P",
            "sub": "seq 2; A row 1",
            "state": "applies"
          },
          {
            "name": "E",
            "sub": "seq 3; id = 3",
            "state": "applies"
          }
        ]
      }
    ],
    "trace": "seq file    kind              contents\n1   A       data              ids 1, 2, 3, 4\n2   P       position deletes  A row 1\n3   E       equality deletes  id = 3\n3   B       data              ids 3\n\nDuckDB 2.0.0: (1, Pune), (3, Surat), (4, Agra)\nPyIceberg 0.12.0: refuses: PyIceberg does not yet support equality deletes"
  },
  {
    "name": "Commit 4",
    "note": "A later file also contains id 3. The old equality delete does not reach forward, so the table now has two rows with id 3.",
    "lanes": [
      {
        "title": "Data files",
        "tiles": [
          {
            "name": "A",
            "sub": "seq 1; ids 1, 2, 3, 4",
            "state": "live"
          },
          {
            "name": "B",
            "sub": "seq 3; ids 3",
            "state": "live"
          },
          {
            "name": "C",
            "sub": "seq 4; ids 3, 5",
            "state": "live"
          }
        ]
      },
      {
        "title": "Delete files",
        "tiles": [
          {
            "name": "P",
            "sub": "seq 2; A row 1",
            "state": "applies"
          },
          {
            "name": "E",
            "sub": "seq 3; id = 3",
            "state": "applies"
          }
        ]
      }
    ],
    "trace": "seq file    kind              contents\n1   A       data              ids 1, 2, 3, 4\n2   P       position deletes  A row 1\n3   E       equality deletes  id = 3\n3   B       data              ids 3\n4   C       data              ids 3, 5\n\nDuckDB 2.0.0: (1, Pune), (3, Delhi), (3, Surat), (4, Agra), (5, Pune)\nPyIceberg 0.12.0: refuses: PyIceberg does not yet support equality deletes"
  }
];
