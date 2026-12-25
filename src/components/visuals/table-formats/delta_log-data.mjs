// Recorded by lab/crates/m18-table-formats/python/delta_log.py --record. Do not edit.
export const cases = [
  {
    "name": "Version 0",
    "note": "The first commit also records the protocol version and the schema.",
    "trace": "commitInfo  WRITE\nprotocol  reader version 1, writer version 2\nmetaData  schema with columns id, amount\nadd     data-1  827 bytes, 4 rows, id 1 to 4\nids at version 0: [1, 2, 3, 4]",
    "lanes": [
      {
        "title": "Data files at version 0",
        "tiles": [
          {
            "name": "data-1",
            "sub": "",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Version 1",
    "note": "An append is one add action. The commit is the creation of the file ending in 1.json.",
    "trace": "commitInfo  WRITE\nadd     data-2  801 bytes, 2 rows, id 5 to 6\nids at version 1: [1, 2, 3, 4, 5, 6]",
    "lanes": [
      {
        "title": "Data files at version 1",
        "tiles": [
          {
            "name": "data-1",
            "sub": "",
            "state": "read"
          },
          {
            "name": "data-2",
            "sub": "",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Version 2",
    "note": "The file with order 2 is replaced. A reader that replays the log drops data-1 and picks up data-3.",
    "trace": "commitInfo  DELETE\nadd     data-3  817 bytes, 3 rows, id 1 to 4\nremove  data-1  dataChange=true\nids at version 2: [1, 3, 4, 5, 6]",
    "lanes": [
      {
        "title": "Data files at version 2",
        "tiles": [
          {
            "name": "data-1",
            "sub": "",
            "state": "ignored"
          },
          {
            "name": "data-2",
            "sub": "",
            "state": "read"
          },
          {
            "name": "data-3",
            "sub": "",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Version 3",
    "note": "Compaction changes files but not rows, so its actions say dataChange=false. Streaming readers can skip them.",
    "trace": "commitInfo  OPTIMIZE\nremove  data-3  dataChange=false\nremove  data-2  dataChange=false\nadd     data-4  851 bytes, 5 rows, id 1 to 6\nids at version 3: [1, 3, 4, 5, 6]",
    "lanes": [
      {
        "title": "Data files at version 3",
        "tiles": [
          {
            "name": "data-1",
            "sub": "",
            "state": "ignored"
          },
          {
            "name": "data-2",
            "sub": "",
            "state": "ignored"
          },
          {
            "name": "data-3",
            "sub": "",
            "state": "ignored"
          },
          {
            "name": "data-4",
            "sub": "",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Checkpoint",
    "note": "Version 9 was saved as one Parquet file. A reader of version 10 needs that file and one JSON file, not eleven JSON files.",
    "trace": "files in _delta_log: 13\n_last_checkpoint: version 9, size 12\nrows in the checkpoint: 7 add, 3 remove, 1 protocol, 1 metaData\nto read version 10: 1 checkpoint and 1 JSON file",
    "lanes": [
      {
        "title": "Files in _delta_log",
        "tiles": [
          {
            "name": "0.json",
            "sub": "",
            "state": "skipped"
          },
          {
            "name": "1.json",
            "sub": "",
            "state": "skipped"
          },
          {
            "name": "2.json",
            "sub": "",
            "state": "skipped"
          },
          {
            "name": "3.json",
            "sub": "",
            "state": "skipped"
          },
          {
            "name": "4.json",
            "sub": "",
            "state": "skipped"
          },
          {
            "name": "5.json",
            "sub": "",
            "state": "skipped"
          },
          {
            "name": "6.json",
            "sub": "",
            "state": "skipped"
          },
          {
            "name": "7.json",
            "sub": "",
            "state": "skipped"
          },
          {
            "name": "8.json",
            "sub": "",
            "state": "skipped"
          },
          {
            "name": "9.checkpoint.parquet",
            "sub": "",
            "state": "read"
          },
          {
            "name": "9.json",
            "sub": "",
            "state": "skipped"
          },
          {
            "name": "10.json",
            "sub": "",
            "state": "read"
          },
          {
            "name": "_last_checkpoint",
            "sub": "",
            "state": "read"
          }
        ]
      }
    ]
  }
];
