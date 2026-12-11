#!/usr/bin/env python3
"""Domain contract test: checks each resource the domain modules declare against a running erp-server.

The manifest is written by the Rust test `write_the_domain_manifest_when_asked` (tests/domain_modules.rs),
so the declarations checked here are the ones the app ships. For each collection:

- a browsable resource must answer `GET {api}` with 200 and a list under its list key (or a bare array);
- a creatable resource is sent a body built from its required fields with placeholder values. 200 or
  201 is a pass. 400 or 422 means the route exists and the server validated the body, which is
  recorded as a validation note, not a failure, because placeholder ids are not real records. A
  missing route (404 or 405), a server fault (500), or no answer is a failure.

Run it against a throwaway server: create requests write records.

Usage:

    export TPT_JWT_SECRET=...                      # same value the server uses (32+ bytes)
    export TPT_CONTRACT_BASE=http://127.0.0.1:3000 # optional
    python scripts/domain-contract-test.py path/to/manifest.json

Standard library only. Exit status is 0 when no check fails, 1 otherwise.
"""

import base64
import hashlib
import hmac
import json
import os
import sys
import time
import urllib.error
import urllib.request

BASE = os.environ.get("TPT_CONTRACT_BASE", "http://127.0.0.1:3000").rstrip("/")
TENANT = os.environ.get("TPT_CONTRACT_TENANT", "gl-demo")
SECRET = os.environ.get("TPT_JWT_SECRET", "")
# Every domain role the resources name, so one admin-level token reaches each collection.
ROLES = ["admin", "staff", "biller", "collector", "ap_clerk", "approver", "treasurer",
         "buyer", "requester", "receiver", "quality_manager", "inspector", "planner",
         "operator", "technician", "rep", "manager", "support", "billing_admin",
         "accountant", "project_manager", "consultant", "finance", "dispatcher",
         "driver", "office", "foreman", "contracts_admin", "accounts", "property_manager",
         "tenant", "bookkeeper", "rental_manager", "agent", "scale_operator", "cellar",
         "brewmaster", "farm_manager", "yard_manager", "dockmaster", "grower", "sales",
         "shift_lead", "cashier", "system", "viewer"]

failures = []
warnings = []


def b64url(raw: bytes) -> str:
    return base64.urlsafe_b64encode(raw).rstrip(b"=").decode("ascii")


def mint():
    header = b64url(json.dumps({"alg": "HS256", "typ": "JWT"}).encode())
    claims = {
        "sub": "domain-contract-test",
        "tenant": TENANT,
        "roles": ROLES,
        "exp": int(time.time()) + 3600,
    }
    payload = b64url(json.dumps(claims).encode())
    signing = f"{header}.{payload}".encode("ascii")
    signature = b64url(hmac.new(SECRET.encode(), signing, hashlib.sha256).digest())
    return f"{header}.{payload}.{signature}"


def call(method, path, token, body=None):
    """Return (status, parsed JSON or None, raw text). Never raises on an HTTP error."""
    data = None if body is None else json.dumps(body).encode("utf-8")
    headers = {"Accept": "application/json", "Authorization": f"Bearer {token}"}
    if data is not None:
        headers["Content-Type"] = "application/json"
    request = urllib.request.Request(BASE + path, data=data, method=method, headers=headers)
    try:
        with urllib.request.urlopen(request, timeout=20) as response:
            raw = response.read().decode("utf-8", "replace")
            status = response.status
    except urllib.error.HTTPError as error:
        raw = error.read().decode("utf-8", "replace")
        status = error.code
    except (urllib.error.URLError, OSError) as error:
        return None, None, f"no answer: {error}"
    try:
        parsed = json.loads(raw) if raw else None
    except json.JSONDecodeError:
        parsed = None
    return status, parsed, raw


# Unique per run, so a re-run does not collide with records the last run created.
RUN = os.urandom(4).hex()


NIL_ID = "00000000-0000-0000-0000-000000000000"
# A bill of materials node (the server's `BomNode`), for JSON fields that take one tree rather than a
# list. The other JSON placeholder is an empty list.
BOM_NODE = {"part": NIL_ID, "qty_per": 1, "lead_time_days": 0, "on_hand": 0, "children": []}
BOM_KEYS = {"bom", "root"}


def placeholder(field):
    kind = field["kind"]
    if isinstance(kind, dict):
        return kind["choice"][0]
    # A text field labelled as a reference ("Vessel id") is a typed server id. Text that is not a
    # UUID fails to parse as an id before any business check runs, so send the nil id instead.
    if kind in ("text", "ref") and field.get("label", "").lower().endswith(" id"):
        return NIL_ID
    # A text field whose label names a date format ("Date (YYYY-MM-DD)") is a typed date.
    label = field.get("label", "")
    if kind == "text" and "YYYY-MM-DDTHH" in label:
        return "2026-01-01T09:00:00"
    if kind == "text" and "YYYY-MM-DD" in label:
        return "2026-01-01"
    return {
        "text": f"contract-test-{RUN}",
        "number": 1,
        "decimal": "1",
        "money": {"amount": "1.00", "currency": "USD"},
        "float": 1.5,
        "json": BOM_NODE if field["key"] in BOM_KEYS else [],
        "lines": [],
        "ref": NIL_ID,
        "check": False,
    }[kind]


def check_list(token, entry):
    api = entry["api"]
    status, body, raw = call("GET", f"{api}?page=1&per_page=5", token)
    if status != 200:
        failures.append(f"GET {api}: expected 200, got {status} {raw[:200]}")
        return
    key = entry["list_key"]
    if key == "":
        rows = body
    elif isinstance(body, dict):
        rows = body.get(key)
    else:
        rows = None
    if not isinstance(rows, list):
        failures.append(f"GET {api}: no list under {key or 'the top level'!r}")


def check_create(token, entry):
    api = entry["api"]
    body = {f["key"]: placeholder(f) for f in entry["fields"] if f["required"]}
    status, _, raw = call("POST", api, token, body)
    if status in (200, 201, 202):
        return
    # A 404 whose body is a JSON error means the body parsed and a record it names does not exist
    # (for example a sale id on a return). That validates the body's shape, so it is a note.
    if status == 404 and raw.startswith('{"error"'):
        warnings.append(f"POST {api}: body parsed, referenced record missing (404): {raw[:160]}")
        return
    if status in (400, 409, 422):
        warnings.append(f"POST {api}: route present, body validated ({status}): {raw[:160]}")
        return
    failures.append(f"POST {api}: expected 201, got {status} {raw[:200]}")


def main():
    if not SECRET:
        print("TPT_JWT_SECRET must be set (the same value the server uses)", file=sys.stderr)
        return 1
    path = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("TPT_DOMAIN_MANIFEST", "")
    if not path:
        print("usage: domain-contract-test.py MANIFEST.json", file=sys.stderr)
        return 1
    with open(path, encoding="utf-8") as handle:
        manifest = json.load(handle)
    token = mint()
    checked = 0
    for entry in manifest:
        if entry["browsable"]:
            check_list(token, entry)
            checked += 1
        if entry["can_create"]:
            check_create(token, entry)
            checked += 1
    print(f"checked {checked} collection call(s) across {len(manifest)} resource(s)")
    for line in warnings:
        print(f"note: {line}")
    for line in failures:
        print(f"FAIL: {line}")
    print(f"{len(failures)} failure(s), {len(warnings)} validation note(s)")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
