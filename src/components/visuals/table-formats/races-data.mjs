// Recorded by lab/crates/m18-table-formats/python/races.py --record. Do not edit.
export const cases = [
  {
    "name": "Two appends",
    "note": "Writer 2 loses the swap, builds a new manifest list on top of version 3, and succeeds. Its data file and manifest are reused.",
    "trace": "writer 1: append 7 -> committed\nwriter 2: append 8 -> committed, retries: 1\nsnapshots: 4, ids: [1, 2, 3, 4, 5, 6, 7, 8]",
    "lanes": [
      {
        "title": "Both started from version 2",
        "tiles": [
          {
            "name": "writer 1",
            "sub": "append 7",
            "state": "won"
          },
          {
            "name": "writer 2",
            "sub": "append 8",
            "state": "won"
          }
        ]
      }
    ]
  },
  {
    "name": "No retries",
    "note": "The same race with retries turned off shows the bare result of the lost swap.",
    "trace": "writer 1: append 7 -> committed\nwriter 2: append 8 -> failed, retries: 0\nCommitFailedException: Requirement failed: branch main has changed: expected id 9022197597861432423, found 6849590774825624687\nsnapshots: 3, ids: [1, 2, 3, 4, 5, 6, 7]",
    "lanes": [
      {
        "title": "Both started from version 2",
        "tiles": [
          {
            "name": "writer 1",
            "sub": "append 7",
            "state": "won"
          },
          {
            "name": "writer 2",
            "sub": "append 8",
            "state": "lost"
          }
        ]
      }
    ]
  },
  {
    "name": "Deletes, same file",
    "note": "Both rewrote the file that holds 1 to 3. Replaying writer 2 would bring order 1 back, so the commit must fail.",
    "trace": "writer 1: delete 1 -> committed\nwriter 2: delete 2 -> failed, retries: 1\nValidationException: Added data files were found matching the filter for snapshots set()!\nsnapshots: 3, ids: [2, 3, 4, 5, 6]",
    "lanes": [
      {
        "title": "Both started from version 2",
        "tiles": [
          {
            "name": "writer 1",
            "sub": "delete 1",
            "state": "won"
          },
          {
            "name": "writer 2",
            "sub": "delete 2",
            "state": "lost"
          }
        ]
      }
    ]
  },
  {
    "name": "Deletes, two files",
    "note": "The writers touched different files. Column bounds show that writer 1's new file cannot contain order 5, so writer 2 retries and commits.",
    "trace": "writer 1: delete 1 -> committed\nwriter 2: delete 5 -> committed, retries: 1\nsnapshots: 4, ids: [2, 3, 4, 6]",
    "lanes": [
      {
        "title": "Both started from version 2",
        "tiles": [
          {
            "name": "writer 1",
            "sub": "delete 1",
            "state": "won"
          },
          {
            "name": "writer 2",
            "sub": "delete 5",
            "state": "won"
          }
        ]
      }
    ]
  },
  {
    "name": "Append, then delete",
    "note": "Order 9 cannot match the condition id = 2, so the delete is still valid on top of version 3.",
    "trace": "writer 1: append 9 -> committed\nwriter 2: delete 2 -> committed, retries: 1\nsnapshots: 4, ids: [1, 3, 4, 5, 6, 9]",
    "lanes": [
      {
        "title": "Both started from version 2",
        "tiles": [
          {
            "name": "writer 1",
            "sub": "append 9",
            "state": "won"
          },
          {
            "name": "writer 2",
            "sub": "delete 2",
            "state": "won"
          }
        ]
      }
    ]
  },
  {
    "name": "Append a match",
    "note": "Writer 1 added a row that writer 2's condition covers. Committing would leave order 9 behind, as if the delete had missed it.",
    "trace": "writer 1: append 9 -> committed\nwriter 2: delete ids >= 5 -> failed, retries: 1\nValidationException: Added data files were found matching the filter for snapshots set()!\nsnapshots: 3, ids: [1, 2, 3, 4, 5, 6, 9]",
    "lanes": [
      {
        "title": "Both started from version 2",
        "tiles": [
          {
            "name": "writer 1",
            "sub": "append 9",
            "state": "won"
          },
          {
            "name": "writer 2",
            "sub": "delete ids >= 5",
            "state": "lost"
          }
        ]
      }
    ]
  },
  {
    "name": "Schema change",
    "note": "The schema changed but the branch did not move, so writer 2's requirements still hold and no retry is needed.",
    "trace": "writer 1: add column city -> committed\nwriter 2: append 8 -> committed, retries: 0\nsnapshots: 3, ids: [1, 2, 3, 4, 5, 6, 8]",
    "lanes": [
      {
        "title": "Both started from version 2",
        "tiles": [
          {
            "name": "writer 1",
            "sub": "add column city",
            "state": "won"
          },
          {
            "name": "writer 2",
            "sub": "append 8",
            "state": "won"
          }
        ]
      }
    ]
  }
];
