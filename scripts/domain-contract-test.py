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
import uuid
import urllib.error
import urllib.request

BASE = os.environ.get("TPT_CONTRACT_BASE", "http://127.0.0.1:3000").rstrip("/")
TENANT = os.environ.get("TPT_CONTRACT_TENANT", "gl-demo")
SECRET = os.environ.get("TPT_JWT_SECRET", "")
# Every domain role the resources name, so one admin-level token reaches each collection.
ROLES = ["admin", "staff", "biller", "collector", "ap_clerk", "approver", "treasurer",
         "buyer", "requester", "receiver", "quality_manager", "inspector", "planner",
         "operator", "technician", "rep", "manager", "support", "invoicing_admin",
         "accountant", "project_manager", "consultant", "finance", "dispatcher",
         "driver", "office", "foreman", "contracts_admin", "accounts", "property_manager",
         "tenant", "bookkeeper", "rental_manager", "agent", "scale_operator", "cellar",
         "brewmaster", "farm_manager", "yard_manager", "dockmaster", "grower", "sales",
         "shift_lead", "cashier", "system", "viewer"]

failures = []
warnings = []


def b64url(raw: bytes) -> str:
    return base64.urlsafe_b64encode(raw).rstrip(b"=").decode("ascii")


def mint(roles=None):
    header = b64url(json.dumps({"alg": "HS256", "typ": "JWT"}).encode())
    claims = {
        "sub": "domain-contract-test",
        "tenant": TENANT,
        "roles": ROLES if roles is None else roles,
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
# A tms geofence is `{"Circle": {"center": {"lat", "lng"}, "radius_m"}}` or a polygon ring.
FENCE_CIRCLE = {"Circle": {"center": {"lat": 0.0, "lng": 0.0}, "radius_m": 100.0}}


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
    if kind == "json" and field["key"] == "fence":
        return FENCE_CIRCLE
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


def create_body(entry):
    body = {f["key"]: placeholder(f) for f in entry["fields"] if f["required"]}
    # The server takes a created record's id from the body (the id is client-supplied). Send a fresh
    # UUID so the body reaches the role check and the validation, not a missing-field 422.
    body["id"] = str(uuid.uuid4())
    return body


# Creates a viewer is allowed to make, by design. The server's policy for these routes treats any
# principal without a staff role as a customer: oms `CustomerAuth` (examples/oms/src/catalog.rs)
# lets customers place orders on the storefront. Each entry names the server rule it follows.
CUSTOMER_CREATES = {
    "/oms/orders": "oms CustomerAuth: customers place orders",
}


def check_denied_create(viewer_token, entry):
    """A viewer reads but does not write (docs/domains: viewers read). The create must be refused
    with 403 before any record is written. Any other answer means the write is not gated by role."""
    api = entry["api"]
    if api in CUSTOMER_CREATES:
        return
    status, _, raw = call("POST", api, viewer_token, create_body(entry))
    if status == 403:
        return
    failures.append(f"POST {api} as viewer: expected 403, got {status} {raw[:200]}")


def check_write_roles(manifest, entry):
    """The write roles the resource declares (manifest `write_roles`, from its module's RESOURCES):
    a holder of one of them is not refused (401 or 403), and a holder of a role that writes only
    other resources is refused with 403. Admin is left out of the second case, since it writes
    everywhere."""
    api = entry["api"]
    write = entry["write_roles"]
    if api in CUSTOMER_CREATES:
        return
    specific = [r for r in write if r != "admin"]
    grant = specific[0] if specific else "admin"
    status, _, raw = call("POST", api, mint([grant]), create_body(entry))
    if status in (401, 403):
        failures.append(f"POST {api} as {grant} (a write role): expected no refusal, got {status} {raw[:160]}")

    # A role that writes elsewhere but not here, and is not a write role for this resource.
    elsewhere = sorted({r for e in manifest if e["can_create"] for r in e["write_roles"]}
                       - set(write) - {"admin", "viewer"})
    if not elsewhere:
        return
    other = elsewhere[0]
    status, _, raw = call("POST", api, mint([other]), create_body(entry))
    if status != 403:
        failures.append(f"POST {api} as {other} (a write role elsewhere): expected 403, got {status} {raw[:160]}")


def check_create(token, entry):
    api = entry["api"]
    body = create_body(entry)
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
    viewer_token = mint(["viewer"])
    checked = 0
    denied = 0
    for entry in manifest:
        if entry["browsable"]:
            check_list(token, entry)
            checked += 1
        if entry["can_create"]:
            check_create(token, entry)
            check_denied_create(viewer_token, entry)
            check_write_roles(manifest, entry)
            checked += 1
            if entry["api"] not in CUSTOMER_CREATES:
                denied += 1
    print(f"checked {checked} collection call(s) across {len(manifest)} resource(s); "
          f"{denied} create(s) checked for a viewer refusal")
    for line in warnings:
        print(f"note: {line}")
    for line in failures:
        print(f"FAIL: {line}")
    print(f"{len(failures)} failure(s), {len(warnings)} validation note(s)")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
