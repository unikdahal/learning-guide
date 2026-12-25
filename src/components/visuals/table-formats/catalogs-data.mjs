// Recorded by lab/crates/m18-table-formats/python/catalogs.py --record. Do not edit.
export const cases = [
  {
    "name": "SQL catalog",
    "note": "The whole catalog entry is one row. A commit replaces one string with another, but only if the old string is still there.",
    "trace": "after create\nshop.orders\ncurrent:  .../metadata/00000-<uuid>.metadata.json\nprevious: None\n\nafter one append\nshop.orders\ncurrent:  .../metadata/00001-<uuid>.metadata.json\nprevious: .../metadata/00000-<uuid>.metadata.json",
    "lanes": [
      {
        "title": "What the catalog stores",
        "tiles": [
          {
            "name": "shop.orders",
            "sub": "name to metadata location",
            "state": "live"
          }
        ]
      }
    ]
  },
  {
    "name": "Load",
    "note": "The client asks for configuration once, then loads the table. The answer carries the metadata itself, so no metadata file has to be read.",
    "trace": "GET /v1/config -> 200\nGET /v1/namespaces/shop/tables/orders -> 200\n  returns the full metadata, now at version 00001",
    "lanes": [
      {
        "title": "Requests",
        "tiles": [
          {
            "name": "GET",
            "sub": "/v1/config",
            "state": "read"
          },
          {
            "name": "GET",
            "sub": "/v1/namespaces/shop/tables/orders",
            "state": "read"
          }
        ]
      }
    ]
  },
  {
    "name": "Commit",
    "note": "The client sends what must still be true and what to change. The server writes the metadata file and moves its pointer.",
    "trace": "POST /v1/namespaces/shop/tables/orders -> 200\n  requires type=assert-ref-snapshot-id, ref=main, snapshot-id=<id>\n  requires type=assert-table-uuid, uuid=<id>\n  update   add-snapshot\n  update   set-snapshot-ref\n  returns the full metadata, now at version 00002",
    "lanes": [
      {
        "title": "Requests",
        "tiles": [
          {
            "name": "POST",
            "sub": "/v1/namespaces/shop/tables/orders",
            "state": "won"
          }
        ]
      }
    ]
  },
  {
    "name": "Conflict",
    "note": "This client still believed in the old branch head. The server answers 409, the client reloads, rebuilds and tries again.",
    "trace": "POST /v1/namespaces/shop/tables/orders -> 409\n  requires type=assert-ref-snapshot-id, ref=main, snapshot-id=<id>\n  requires type=assert-table-uuid, uuid=<id>\n  update   add-snapshot\n  update   set-snapshot-ref\n  Requirement failed: branch main has changed: expected id <a>, found <b>\nGET /v1/namespaces/shop/tables/orders -> 200\n  returns the full metadata, now at version 00002\nPOST /v1/namespaces/shop/tables/orders -> 200\n  requires type=assert-table-uuid, uuid=<id>\n  requires type=assert-ref-snapshot-id, ref=main, snapshot-id=<id>\n  update   add-snapshot\n  update   set-snapshot-ref\n  returns the full metadata, now at version 00003",
    "lanes": [
      {
        "title": "Requests",
        "tiles": [
          {
            "name": "POST",
            "sub": "/v1/namespaces/shop/tables/orders",
            "state": "lost"
          },
          {
            "name": "GET",
            "sub": "/v1/namespaces/shop/tables/orders",
            "state": "read"
          },
          {
            "name": "POST",
            "sub": "/v1/namespaces/shop/tables/orders",
            "state": "won"
          }
        ]
      }
    ]
  }
];
