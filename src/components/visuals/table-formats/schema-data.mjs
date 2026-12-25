// Recorded by lab/crates/m18-table-formats/python/schema.py --record. Do not edit.
export const cases = [
  {
    "name": "Start",
    "note": "Names and IDs agree. Both ways of matching give the same rows.",
    "code": null,
    "trace": "table schema: 1: id long, 2: price double, 3: note string, 4: units int\nnames in the first file: 1: id, 2: price, 3: note, 4: units\nmatched by ID:\n  {\"id\": 1, \"price\": 9.5, \"note\": \"gift\", \"units\": 1}\n  {\"id\": 2, \"price\": 20.0, \"note\": \"rush\", \"units\": 2}\nmatched by name:\n  {\"id\": 1, \"price\": 9.5, \"note\": \"gift\", \"units\": 1}\n  {\"id\": 2, \"price\": 20.0, \"note\": \"rush\", \"units\": 2}",
    "lanes": [
      {
        "title": "Table columns, looked up in the first data file",
        "tiles": [
          {
            "name": "1: id",
            "sub": "file column id",
            "state": "read"
          },
          {
            "name": "2: price",
            "sub": "file column price",
            "state": "read"
          },
          {
            "name": "3: note",
            "sub": "file column note",
            "state": "read"
          },
          {
            "name": "4: units",
            "sub": "file column units",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Rename",
    "note": "Field 2 is still field 2. A reader that matched names would lose every old price.",
    "code": "rename price to amount",
    "trace": "table schema: 1: id long, 2: amount double, 3: note string, 4: units int\nnames in the first file: 1: id, 2: price, 3: note, 4: units\nmatched by ID:\n  {\"id\": 1, \"amount\": 9.5, \"note\": \"gift\", \"units\": 1}\n  {\"id\": 2, \"amount\": 20.0, \"note\": \"rush\", \"units\": 2}\nmatched by name:\n  {\"id\": 1, \"amount\": null, \"note\": \"gift\", \"units\": 1}\n  {\"id\": 2, \"amount\": null, \"note\": \"rush\", \"units\": 2}",
    "lanes": [
      {
        "title": "Table columns, looked up in the first data file",
        "tiles": [
          {
            "name": "1: id",
            "sub": "file column id",
            "state": "read"
          },
          {
            "name": "2: amount",
            "sub": "file column price",
            "state": "read"
          },
          {
            "name": "3: note",
            "sub": "file column note",
            "state": "read"
          },
          {
            "name": "4: units",
            "sub": "file column units",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Drop, then add",
    "note": "The new note is field 5. The old text belongs to field 3 and stays hidden. Matching by name would bring deleted values back.",
    "code": "drop note; add note string",
    "trace": "table schema: 1: id long, 2: amount double, 4: units int, 5: note string\nnames in the first file: 1: id, 2: price, 3: note, 4: units\nmatched by ID:\n  {\"id\": 1, \"amount\": 9.5, \"units\": 1, \"note\": null}\n  {\"id\": 2, \"amount\": 20.0, \"units\": 2, \"note\": null}\nmatched by name:\n  {\"id\": 1, \"amount\": null, \"units\": 1, \"note\": \"gift\"}\n  {\"id\": 2, \"amount\": null, \"units\": 2, \"note\": \"rush\"}",
    "lanes": [
      {
        "title": "Table columns, looked up in the first data file",
        "tiles": [
          {
            "name": "1: id",
            "sub": "file column id",
            "state": "read"
          },
          {
            "name": "2: amount",
            "sub": "file column price",
            "state": "read"
          },
          {
            "name": "4: units",
            "sub": "file column units",
            "state": "read"
          },
          {
            "name": "5: note",
            "sub": "not in this file, reads as null",
            "state": "ignored"
          }
        ]
      }
    ]
  },
  {
    "name": "Widen and move",
    "note": "The file still stores a 4-byte integer. The reader widens it, and column order is only a matter of the schema.",
    "code": "units int to long, moved first",
    "trace": "table schema: 4: units long, 1: id long, 2: amount double, 5: note string\nnames in the first file: 1: id, 2: price, 3: note, 4: units\nmatched by ID:\n  {\"units\": 1, \"id\": 1, \"amount\": 9.5, \"note\": null}\n  {\"units\": 2, \"id\": 2, \"amount\": 20.0, \"note\": null}\nmatched by name:\n  {\"units\": 1, \"id\": 1, \"amount\": null, \"note\": \"gift\"}\n  {\"units\": 2, \"id\": 2, \"amount\": null, \"note\": \"rush\"}",
    "lanes": [
      {
        "title": "Table columns, looked up in the first data file",
        "tiles": [
          {
            "name": "4: units",
            "sub": "file column units",
            "state": "read"
          },
          {
            "name": "1: id",
            "sub": "file column id",
            "state": "read"
          },
          {
            "name": "2: amount",
            "sub": "file column price",
            "state": "read"
          },
          {
            "name": "5: note",
            "sub": "not in this file, reads as null",
            "state": "ignored"
          }
        ]
      }
    ]
  }
];
