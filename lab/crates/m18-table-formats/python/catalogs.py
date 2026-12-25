"""Article: Catalogs. Watch the pointer in a SQL catalog, then the requests of a REST client.
Run from lab/: python3 crates/m18-table-formats/python/catalogs.py
The REST server here is a teaching stub over the SQL catalog. It implements the few routes this
client calls and has no authentication.
"""
import json
import logging
import re
import sqlite3
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import pyarrow as pa
from pyiceberg.catalog.rest import RestCatalog
from pyiceberg.exceptions import CommitFailedException
from pyiceberg.table import CommitTableRequest

from common import run, warehouse

SCHEMA = pa.schema([("id", pa.int64()), ("amount", pa.int64())])


def serve(backend, log):
    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def reply(self, status, body):
            data = json.dumps(body).encode()
            log.append({"call": f"{self.command} {self.path.split('?')[0]}", "status": status, "request": self.sent, "response": body})
            self.send_response(status)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

        def table(self, t):
            return {"metadata-location": t.metadata_location, "metadata": json.loads(t.metadata.model_dump_json()), "config": {}}

        def do_GET(self):
            self.sent = None
            if self.path.startswith("/v1/config"):
                return self.reply(200, {"defaults": {}, "overrides": {}})
            if self.path.split("?")[0].endswith("/tables/orders"):
                return self.reply(200, self.table(backend.load_table("shop.orders")))
            return self.reply(404, {"error": {"message": "not found", "type": "NoSuchTableException", "code": 404}})

        def do_POST(self):
            self.sent = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            request = CommitTableRequest.model_validate({**self.sent, "identifier": {"namespace": ["shop"], "name": "orders"}})
            try:
                backend.commit_table(backend.load_table("shop.orders"), request.requirements, request.updates)
            except CommitFailedException as error:
                return self.reply(409, {"error": {"message": str(error), "type": "CommitFailedException", "code": 409}})
            return self.reply(200, self.table(backend.load_table("shop.orders")))

    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


def main(say, case):
    logging.getLogger("pyiceberg").setLevel(logging.ERROR)
    with warehouse() as (root, catalog):
        table = catalog.create_table("shop.orders", schema=SCHEMA, properties={"commit.retry.min-wait-ms": "1"})

        def pointer():
            row = sqlite3.connect(root / "catalog.db").execute("SELECT table_namespace, table_name, metadata_location, previous_metadata_location FROM iceberg_tables").fetchone()
            short = [re.sub(r".*/metadata/(\d+)-.*", r".../metadata/\1-<uuid>.metadata.json", str(v)) if v else None for v in row[2:]]
            return f"{row[0]}.{row[1]}\ncurrent:  {short[0]}\nprevious: {short[1]}"

        say("=== SQL catalog row after create\n" + pointer())
        first = pointer()
        table.append(pa.table({"id": [1], "amount": [10]}, schema=SCHEMA))
        say("=== SQL catalog row after one append\n" + pointer())
        case("SQL catalog", note="The whole catalog entry is one row. A commit replaces one string with another, but only if the old string is still there.",
             trace="after create\n" + first + "\n\nafter one append\n" + pointer(), lanes=[{"title": "What the catalog stores", "tiles": [
                 {"name": "shop.orders", "sub": "name to metadata location", "state": "live"}]}])

        log = []
        server = serve(catalog, log)
        rest = RestCatalog("rest", uri=f"http://127.0.0.1:{server.server_port}")
        mine, other = rest.load_table("shop.orders"), rest.load_table("shop.orders")

        def show(label, note, entries):
            lines = []
            for e in entries:
                lines.append(f"{e['call']} -> {e['status']}")
                if e["request"]:
                    for r in e["request"]["requirements"]:
                        lines.append("  requires " + ", ".join(f"{k}={'<id>' if 'id' in k and v is not None else v}" for k, v in r.items()))
                    for u in e["request"]["updates"]:
                        lines.append("  update   " + u["action"])
                if e["status"] == 409:
                    lines.append("  " + re.sub(r"id \d+, found \d+", "id <a>, found <b>", e["response"]["error"]["message"]))
                elif "metadata-location" in e["response"]:
                    lines.append("  returns the full metadata, now at version " + re.search(r"/(\d+)-", e["response"]["metadata-location"])[1])
            text = "\n".join(lines)
            say(f"=== {label}\n{text}")
            case(label, note=note, trace=text, lanes=[{"title": "Requests", "tiles": [
                {"name": e["call"].split(" ")[0], "sub": e["call"].split(" ")[1], "state": "lost" if e["status"] == 409 else "read" if e["call"].startswith("GET") else "won"} for e in entries]}])

        show("Load", "The client asks for configuration once, then loads the table. The answer carries the metadata itself, so no metadata file has to be read.", log[:2])
        start = len(log)
        mine.append(pa.table({"id": [2], "amount": [20]}, schema=SCHEMA))
        show("Commit", "The client sends what must still be true and what to change. The server writes the metadata file and moves its pointer.", log[start:])
        start = len(log)
        other.append(pa.table({"id": [3], "amount": [30]}, schema=SCHEMA))
        show("Conflict", "This client still believed in the old branch head. The server answers 409, the client reloads, rebuilds and tries again.", log[start:])
        say("ids:", sorted(catalog.load_table("shop.orders").scan().to_arrow()["id"].to_pylist()))
        server.shutdown()


run("catalogs", main)
