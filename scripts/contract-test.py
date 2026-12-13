#!/usr/bin/env python3
"""Contract test: calls each endpoint the app uses (spec 3.3) against a running erp-server.

Checks the status code and the response field names, so drift between this app and the server
shows up as a failure. Standard library only.

Usage (server started from tpt-erp-rust with the same secret):

    export TPT_JWT_SECRET=...          # at least 32 bytes, same value the server uses
    export TPT_CONTRACT_BASE=http://127.0.0.1:3000   # optional, this is the default
    export TPT_CONTRACT_TENANT=gl-demo               # optional, the tenant slug in the token
    python scripts/contract-test.py

Exit status is 0 when every check passes and 1 otherwise.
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
import uuid

BASE = os.environ.get("TPT_CONTRACT_BASE", "http://127.0.0.1:3000").rstrip("/")
TENANT = os.environ.get("TPT_CONTRACT_TENANT", "gl-demo")
SECRET = os.environ.get("TPT_JWT_SECRET", "")
PERIOD = os.environ.get("TPT_CONTRACT_PERIOD", "2026-12")

failures = []


def b64url(raw: bytes) -> str:
    return base64.urlsafe_b64encode(raw).rstrip(b"=").decode("ascii")


def mint(roles, subject="contract-test"):
    """HS256 token with the claims the server reads: sub, tenant, roles, exp."""
    header = b64url(json.dumps({"alg": "HS256", "typ": "JWT"}).encode())
    claims = {
        "sub": subject,
        "tenant": TENANT,
        "roles": roles,
        "exp": int(time.time()) + 3600,
    }
    payload = b64url(json.dumps(claims).encode())
    signing = f"{header}.{payload}".encode("ascii")
    signature = b64url(hmac.new(SECRET.encode(), signing, hashlib.sha256).digest())
    return f"{header}.{payload}.{signature}"


def call(method, path, token=None, body=None):
    """Return (status, parsed JSON or None). HTTP errors are returned, not raised."""
    data = None
    headers = {"Accept": "application/json"}
    if token is not None:
        headers["Authorization"] = f"Bearer {token}"
    if isinstance(body, bytes):
        data = body
        headers["Content-Type"] = "application/json"
    elif body is not None:
        data = json.dumps(body).encode("utf-8")
        headers["Content-Type"] = "application/json"
    request = urllib.request.Request(BASE + path, data=data, method=method, headers=headers)
    try:
        with urllib.request.urlopen(request, timeout=10) as response:
            status, raw = response.status, response.read()
    except urllib.error.HTTPError as error:
        status, raw = error.code, error.read()
    except urllib.error.URLError as error:
        raise SystemExit(f"cannot reach {BASE}: {error.reason}")
    try:
        parsed = json.loads(raw.decode("utf-8")) if raw else None
    except (UnicodeDecodeError, json.JSONDecodeError):
        parsed = None
    return status, parsed


def check(name, condition, detail=""):
    if condition:
        print(f"PASS  {name}")
    else:
        print(f"FAIL  {name}{(' - ' + detail) if detail else ''}")
        failures.append(name)


def has_fields(obj, fields):
    return isinstance(obj, dict) and all(field in obj for field in fields)


def check_rates():
    """Rate cards (ask A34, rates.md section 5). Used by the rates module, which a build enables
    with `enabled_modules = ["gl", "rates"]`. Drafting needs rate_admin; a second rate_admin
    publishes, and the author may not publish their own version."""
    viewer = mint(["viewer"], "contract-viewer")
    no_role = mint([], "contract-none")
    author = mint(["rate_admin"], "contract-rate-author")
    approver = mint(["rate_admin"], "contract-rate-approver")

    status, _ = call("GET", "/rates/cards", no_role)
    check("GET /rates/cards with no rates role is 403", status == 403, f"got {status}")

    status, body = call("GET", "/rates/cards", viewer)
    check("GET /rates/cards as viewer is 200", status == 200, f"got {status}")
    check("GET /rates/cards returns a list", isinstance(body, list), f"body {body!r}")

    card_body = {
        "name": f"contract {uuid.uuid4().hex[:8]}",
        "currency": "USD",
        "facts_schema": [{"name": "class", "kind": "text"}],
        "rounding": {"mode": "half_up", "scale": 2, "scope": "per_line"},
    }
    status, _ = call("POST", "/rates/cards", viewer, card_body)
    check("POST /rates/cards as viewer is 403", status == 403, f"got {status}")

    status, card = call("POST", "/rates/cards", author, card_body)
    check("POST /rates/cards as rate_admin is 201", status == 201, f"got {status} {card!r}")
    check(
        "a new card carries id, name, currency, versions",
        has_fields(card, ["id", "name", "currency", "versions"]),
        f"body {card!r}",
    )
    if not has_fields(card, ["id"]):
        return
    card_id = card["id"]

    draft = {
        "effective_from": "2026-01-01",
        "rules": [{"label": "late fee", "kind": "flat", "amount": "25.00"}],
    }
    status, version = call("POST", f"/rates/cards/{card_id}/versions", author, draft)
    check("POST a draft version as rate_admin is 201", status == 201, f"got {status} {version!r}")
    number = version.get("number") if isinstance(version, dict) else None
    check("a draft carries its version number", isinstance(number, int), f"body {version!r}")
    if not isinstance(number, int):
        return

    status, _ = call("POST", f"/rates/cards/{card_id}/versions/{number}/publish", author)
    check("the author may not publish their own version (403)", status == 403, f"got {status}")

    status, _ = call("POST", f"/rates/cards/{card_id}/versions/{number}/publish", approver)
    check("a second rate_admin publishes (200)", status == 200, f"got {status}")

    facts = {"date": "2026-02-01", "qty": "1", "base": "0", "attrs": {"class": "gold"}}
    status, body = call("POST", "/rates/evaluate", viewer, {"card": card_id, "facts": facts})
    check("POST /rates/evaluate as viewer is 200", status == 200, f"got {status} {body!r}")
    check(
        "evaluate returns a breakdown with lines and a total",
        has_fields(body, ["card", "version", "lines", "total"]),
        f"body {body!r}",
    )
    total = body.get("total") if isinstance(body, dict) else None
    check(
        "the total is a Money object with a decimal string amount",
        has_fields(total, ["amount", "currency"]) and isinstance(total.get("amount"), str),
        f"total {total!r}",
    )

    status, body = call("GET", f"/rates/cards/{card_id}/impact?version={number}", author)
    check("GET impact as rate_admin is 200", status == 200, f"got {status}")
    check(
        "impact carries affected_documents",
        has_fields(body, ["affected_documents"]),
        f"body {body!r}",
    )


def check_wms():
    """Warehouse routes (wms, docs/domains/wms.md section 3), used by the wms module. Viewers read
    stock; receivers post receipts. Each run uses fresh bin and item ids, so reruns do not collide."""
    viewer = mint(["viewer"], "contract-viewer")
    no_role = mint([], "contract-none")
    receiver = mint(["receiver"], "contract-receiver")
    bin_id = str(uuid.uuid4())
    item = str(uuid.uuid4())
    lot = f"LOT-{uuid.uuid4().hex[:8]}"
    stock_path = f"/wms/stock?item={item}&bin={bin_id}"

    status, _ = call("GET", stock_path, no_role)
    check("GET /wms/stock with no wms role is 403", status == 403, f"got {status}")

    status, body = call("GET", stock_path, viewer)
    check("GET /wms/stock as viewer is 200", status == 200, f"got {status} {body!r}")
    check(
        "stock carries bin, item, on_hand, version, lots",
        has_fields(body, ["bin", "item", "on_hand", "version", "lots"]),
        f"body {body!r}",
    )

    status, _ = call("GET", "/wms/stock?item=x&bin=y", viewer)
    check("GET /wms/stock with ids that are not ids is 422", status == 422, f"got {status}")

    receipt = {"bin": bin_id, "item": item, "lot": lot, "qty": 12, "expiry": "2027-03-01"}
    status, _ = call("POST", "/wms/receipts", viewer, receipt)
    check("POST /wms/receipts as viewer is 403", status == 403, f"got {status}")

    status, body = call("POST", "/wms/receipts", receiver, receipt)
    check("POST /wms/receipts as receiver is 201", status == 201, f"got {status} {body!r}")
    check(
        "a receipt answers with lot, qty, on_hand, version",
        has_fields(body, ["lot", "qty", "on_hand", "version"]),
        f"body {body!r}",
    )

    status, body = call("GET", stock_path, viewer)
    lots = body.get("lots") if isinstance(body, dict) else None
    received = [l for l in (lots or []) if isinstance(l, dict) and l.get("lot") == lot]
    check(
        "the received lot shows in the stock with its quantity",
        len(received) == 1 and received[0].get("on_hand") == 12,
        f"lots {lots!r}",
    )
    check(
        "the lot carries lot, expiry, on_hand, serials",
        bool(received) and has_fields(received[0], ["lot", "expiry", "on_hand", "serials"]),
        f"lots {lots!r}",
    )

    status, _ = call("POST", "/wms/receipts", receiver, {**receipt, "expected_version": 99})
    check("a receipt against a stale version is 412", status == 412, f"got {status}")

    # The wms routes answer 400 for any body that does not parse (spec 3.3, "400 bad input"), where
    # the GL journal answers 422 for a wrong field type. Either is a refusal; the receipt must not
    # be accepted. tpt-erp-rust should pick one convention for JSON type errors.
    status, _ = call("POST", "/wms/receipts", receiver, {**receipt, "qty": 2.5})
    check("a fractional receipt quantity is refused (400 or 422)", status in (400, 422), f"got {status}")

    status, _ = call("POST", "/wms/receipts", receiver, {**receipt, "lot": "  "})
    check("a receipt with a blank lot is 422", status == 422, f"got {status}")

    picker = mint(["picker"], "contract-picker")
    pick = {"item": item, "bin": bin_id, "qty": 5, "lot": lot}
    status, _ = call("POST", "/wms/picks", viewer, pick)
    check("POST /wms/picks as viewer is 403", status == 403, f"got {status}")

    status, body = call("POST", "/wms/picks", picker, pick)
    check("POST /wms/picks as picker is 200", status == 200, f"got {status} {body!r}")
    consumed = body.get("consumed") if isinstance(body, dict) else None
    check(
        "a pick answers with the lots it consumed (lot, qty, serials)",
        isinstance(consumed, list)
        and all(has_fields(c, ["lot", "qty", "serials"]) for c in consumed)
        and sum(c.get("qty", 0) for c in consumed) == 5,
        f"body {body!r}",
    )

    status, body = call("POST", "/wms/picks", picker, {**pick, "qty": 100})
    check("a pick larger than the stock is 409", status == 409, f"got {status} {body!r}")
    check(
        "the shortage reply names the problem in an error field",
        has_fields(body, ["error"]),
        f"body {body!r}",
    )

    status, _ = call("POST", "/wms/picks", picker, {**pick, "qty": 1, "expected_version": 99})
    check("a pick against a stale version is 412", status == 412, f"got {status}")

    # Cycle counts (wms.md section 3): a supervisor starts a count for the bin, reconciles it with
    # counted quantities and a reason, and the count is gone after it reconciles.
    supervisor = mint(["supervisor"], "contract-supervisor")
    status, _ = call("POST", "/wms/counts", viewer, {"bin": bin_id})
    check("POST /wms/counts as viewer is 403", status == 403, f"got {status}")

    status, body = call("POST", "/wms/counts", supervisor, {"bin": bin_id})
    check("POST /wms/counts as supervisor is 201", status == 201, f"got {status} {body!r}")
    count_id = body.get("id") if isinstance(body, dict) else None
    check(
        "a count carries id, bin and lines",
        has_fields(body, ["id", "bin", "lines"]) and item in body.get("lines", []),
        f"body {body!r}",
    )
    if count_id:
        counted = [{"item": item, "counted": 4}]
        status, _ = call(
            "POST",
            f"/wms/counts/{count_id}/reconcile",
            viewer,
            {"reason": "Damage", "counts": counted},
        )
        check("reconciling a count as viewer is 403", status == 403, f"got {status}")

        stray = str(uuid.uuid4())
        status, _ = call(
            "POST",
            f"/wms/counts/{count_id}/reconcile",
            supervisor,
            {"reason": "Damage", "counts": [{"item": stray, "counted": 1}]},
        )
        check("a count line not on the count is 422", status == 422, f"got {status}")

        status, body = call(
            "POST",
            f"/wms/counts/{count_id}/reconcile",
            supervisor,
            {"reason": "Damage", "counts": counted},
        )
        check("reconciling a count as supervisor is 200", status == 200, f"got {status} {body!r}")
        result = None
        if isinstance(body, dict) and isinstance(body.get("results"), list):
            result = next((r for r in body["results"] if r.get("item") == item), None)
        check(
            "a reconciled line reports expected, counted, delta and reason",
            result is not None
            and has_fields(result, ["item", "bin", "expected", "counted", "delta", "reason", "new_on_hand"])
            and result["counted"] == 4
            and result["delta"] == 4 - result["expected"]
            and result["reason"] == "Damage",
            f"body {body!r}",
        )

        status, _ = call(
            "POST",
            f"/wms/counts/{count_id}/reconcile",
            supervisor,
            {"reason": "Damage", "counts": counted},
        )
        check("a count reconciled twice is 404", status == 404, f"got {status}")

    # Pallets (docs/domains/wms.md section 3): create from the stock above, read, move, refuse.
    status, body = call(
        "POST",
        "/wms/pallets",
        receiver,
        {"bin": bin_id, "lines": [{"item": item, "lot": lot, "qty": 3}]},
    )
    check("POST /wms/pallets as receiver is 201", status == 201, f"got {status} {body!r}")
    lpn = body.get("lpn") if isinstance(body, dict) else None
    check("a pallet creation answers with lpn and bin", has_fields(body, ["lpn", "bin"]), f"body {body!r}")
    if not lpn:
        return

    status, body = call("GET", f"/wms/pallets/{lpn}", viewer)
    check("GET /wms/pallets/{lpn} as viewer is 200", status == 200, f"got {status} {body!r}")
    check(
        "a pallet carries id, location and lines",
        has_fields(body, ["id", "location", "lines"]),
        f"body {body!r}",
    )
    check(
        "a pallet line carries sku, lot and qty",
        isinstance(body, dict)
        and isinstance(body.get("lines"), list)
        and any(has_fields(l, ["sku", "lot", "qty"]) and l.get("qty") == 3 for l in body["lines"]),
        f"body {body!r}",
    )

    new_bin = str(uuid.uuid4())
    status, _ = call("POST", f"/wms/pallets/{lpn}/move", viewer, {"bin": new_bin})
    check("moving a pallet as viewer is 403", status == 403, f"got {status}")

    status, body = call("POST", f"/wms/pallets/{lpn}/move", receiver, {"bin": new_bin})
    check("moving a pallet as receiver is 200", status == 200, f"got {status} {body!r}")
    status, body = call("GET", f"/wms/pallets/{lpn}", viewer)
    check(
        "after a move the pallet reads at its new bin",
        isinstance(body, dict) and body.get("location") == new_bin,
        f"body {body!r}",
    )

    status, _ = call("GET", f"/wms/pallets/{uuid.uuid4()}", viewer)
    check("an unknown pallet with a well-formed id is 404", status == 404, f"got {status}")


    # Pick waves (wms.md section 3): supervisors and admins plan a route over bins with coordinates.
    wave_bins = [
        {"id": str(uuid.uuid4()), "x": 1, "y": 2},
        {"id": str(uuid.uuid4()), "x": 5, "y": 6},
        {"id": str(uuid.uuid4()), "x": 9, "y": 1},
    ]
    status, _ = call("POST", "/wms/waves", picker, {"bins": wave_bins})
    check("POST /wms/waves as picker is 403", status == 403, f"got {status}")

    status, _ = call("POST", "/wms/waves", supervisor, {"bins": []})
    check("a wave with no bins is 422", status == 422, f"got {status}")

    status, body = call("POST", "/wms/waves", supervisor, {"bins": wave_bins})
    check("POST /wms/waves as supervisor is 200", status == 200, f"got {status} {body!r}")
    check(
        "a wave answers with best, four distances and a route",
        has_fields(body, ["best", "distances", "route"])
        and has_fields(body.get("distances", {}), ["naive", "nearest_neighbor", "batch", "s_shape"]),
        f"body {body!r}",
    )
    sent_ids = sorted(b["id"] for b in wave_bins)
    check(
        "a wave route visits every bin sent, once",
        isinstance(body, dict) and sorted(body.get("route", [])) == sent_ids,
        f"body {body!r}",
    )
    wave_id = body.get("id") if isinstance(body, dict) else None
    check("a wave answers with its id", isinstance(wave_id, str) and wave_id != "", f"body {body!r}")
    if wave_id:
        planned_route = body.get("route", [])
        status, read = call("GET", f"/wms/waves/{wave_id}", picker)
        check("GET /wms/waves/{id} as picker is 200", status == 200, f"got {status} {read!r}")
        check(
            "a picker reads the planned route in the same order",
            isinstance(read, dict) and read.get("route") == planned_route,
            f"body {read!r}",
        )
        status, _ = call("GET", f"/wms/waves/{wave_id}", viewer)
        check("GET /wms/waves/{id} as viewer is 403", status == 403, f"got {status}")
        status, _ = call("GET", f"/wms/waves/{uuid.uuid4()}", picker)
        check("an unknown wave is 404", status == 404, f"got {status}")

def check_inv():
    """Inventory routes (inv, docs/domains/inv.md section 3), used by the inv module. Viewers read
    stock and valuation; storekeepers move stock and open counts; buyers change items. Ids are
    random, so the checks that need a real record only look for the refusal that comes first."""
    viewer = mint(["viewer"], "contract-viewer")
    no_role = mint([], "contract-none")
    storekeeper = mint(["storekeeper"], "contract-storekeeper")
    buyer = mint(["buyer"], "contract-buyer")
    unknown_id = str(uuid.uuid4())

    status, _ = call("GET", "/inv/stock")
    check("GET /inv/stock without a token is 401", status == 401, f"got {status}")

    status, _ = call("GET", "/inv/stock", no_role)
    check("GET /inv/stock with no inv role is 403", status == 403, f"got {status}")

    status, body = call("GET", "/inv/stock", viewer)
    check("GET /inv/stock as viewer is 200", status == 200, f"got {status} {body!r}")
    check(
        "stock is a list under 'stock'",
        isinstance(body, dict) and isinstance(body.get("stock"), list),
        f"body {body!r}",
    )

    status, body = call("GET", "/inv/items", viewer)
    check("GET /inv/items as viewer is 200", status == 200, f"got {status} {body!r}")
    check(
        "items is a list under 'items' with a total",
        isinstance(body, dict) and isinstance(body.get("items"), list) and "total" in body,
        f"body {body!r}",
    )

    status, body = call("GET", "/inv/locations", viewer)
    check("GET /inv/locations as viewer is 200", status == 200, f"got {status} {body!r}")

    status, body = call("GET", "/inv/valuation", viewer)
    check("GET /inv/valuation as viewer is 200", status == 200, f"got {status} {body!r}")
    check(
        "valuation carries items and a total",
        has_fields(body, ["items", "total"]),
        f"body {body!r}",
    )

    # A create body without the server-set audit fields is read, so the role check answers.
    item = {
        "id": unknown_id,
        "sku": "CONTRACT-1",
        "name": "Contract item",
        "unit": "ea",
        "tracking": "none",
        "reorder_point": "0",
        "standard_cost": {"amount": "1.00", "currency": "USD"},
        "active": True,
    }
    status, _ = call("POST", "/inv/items", viewer, item)
    check("POST /inv/items as viewer is 403", status == 403, f"got {status}")

    status, body = call("POST", "/inv/items", buyer, {})
    check("POST /inv/items as buyer with an empty body is 422", status == 422, f"got {status} {body!r}")

    move = {"item": unknown_id, "qty": "1", "reason": "receipt", "to": unknown_id}
    status, _ = call("POST", "/inv/moves", viewer, move)
    check("POST /inv/moves as viewer is 403", status == 403, f"got {status}")

    status, body = call("POST", "/inv/moves", storekeeper, move)
    check(
        "POST /inv/moves with an unknown item is 422",
        status == 422 and isinstance(body, dict) and "error" in body,
        f"got {status} {body!r}",
    )

    status, _ = call("GET", "/inv/moves?item=not-an-id", viewer)
    check("GET /inv/moves with an item that is not an id is 422", status == 422, f"got {status}")

    status, body = call("GET", "/inv/moves", viewer)
    check(
        "GET /inv/moves as viewer is 200 with a 'moves' list",
        status == 200 and isinstance(body, dict) and isinstance(body.get("moves"), list),
        f"got {status} {body!r}",
    )

    status, _ = call("POST", "/inv/counts", viewer, {"location": unknown_id})
    check("POST /inv/counts as viewer is 403", status == 403, f"got {status}")

    status, body = call("POST", "/inv/counts", storekeeper, {"location": unknown_id})
    check(
        "POST /inv/counts with an unknown location is 422",
        status == 422 and isinstance(body, dict) and "error" in body,
        f"got {status} {body!r}",
    )

    status, _ = call("GET", f"/inv/counts/{unknown_id}", viewer)
    check("GET /inv/counts for an unknown sheet is 404", status == 404, f"got {status}")


def main():
    if len(SECRET.encode()) < 32:
        raise SystemExit("TPT_JWT_SECRET must be set and at least 32 bytes")

    accountant = mint(["accountant"], "contract-accountant")
    viewer = mint(["viewer"], "contract-viewer")
    no_role = mint([], "contract-none")

    # GET /health: no auth.
    status, _ = call("GET", "/health")
    check("GET /health is 200 without a token", status == 200, f"got {status}")

    # GET /gl/accounts (spec 3.3).
    status, body = call("GET", "/gl/accounts")
    check("GET /gl/accounts without a token is 401", status == 401, f"got {status}")

    status, body = call("GET", "/gl/accounts", no_role)
    check("GET /gl/accounts with no GL role is 403", status == 403, f"got {status}")

    status, body = call("GET", "/gl/accounts", viewer)
    check("GET /gl/accounts as viewer is 200", status == 200, f"got {status}")
    accounts = body.get("accounts") if isinstance(body, dict) else None
    check("GET /gl/accounts has an 'accounts' list", isinstance(accounts, list), f"body {body!r}")
    accounts = accounts or []
    check("GET /gl/accounts returns at least two accounts", len(accounts) >= 2, f"{len(accounts)}")
    check(
        "account objects carry id, code, name, type",
        all(has_fields(a, ["id", "code", "name", "type"]) for a in accounts),
    )

    status, body = call("GET", "/gl/accounts", accountant)
    check("GET /gl/accounts as accountant is 200", status == 200, f"got {status}")

    # GET /gl/accounts/{id}/balance (spec 3.3).
    if accounts:
        account_id = accounts[0]["id"]
        status, body = call("GET", f"/gl/accounts/{account_id}/balance", viewer)
        check("GET balance as viewer is 200", status == 200, f"got {status}")
        check(
            "balance carries id, code, debits, credits, balance, version",
            has_fields(body, ["id", "code", "debits", "credits", "balance", "version"]),
            f"body {body!r}",
        )
        check(
            "balance amounts are decimal strings",
            isinstance(body, dict)
            and all(isinstance(body.get(k), str) for k in ["debits", "credits", "balance"]),
        )

    status, body = call("GET", f"/gl/accounts/{uuid.uuid4()}/balance", viewer)
    check("GET balance of an unknown account is 404", status == 404, f"got {status}")
    check(
        "error bodies are {\"error\": ...}",
        status != 404 or has_fields(body, ["error"]),
        f"body {body!r}",
    )

    status, _ = call("GET", f"/gl/accounts/{accounts[0]['id'] if accounts else 'x'}/balance")
    check("GET balance without a token is 401", status == 401, f"got {status}")

    # POST /gl/journal (spec 3.3).
    if len(accounts) >= 2:
        debit_id, credit_id = accounts[0]["id"], accounts[1]["id"]
        balanced = {
            "period": PERIOD,
            "memo": "contract test",
            "entries": [
                {"account": debit_id, "side": "debit", "amount": "1.00"},
                {"account": credit_id, "side": "credit", "amount": "1.00"},
            ],
        }

        status, body = call("POST", "/gl/journal", viewer, balanced)
        check("POST /gl/journal as viewer is 403", status == 403, f"got {status}")

        status, body = call("POST", "/gl/journal", accountant, balanced)
        check(
            f"POST /gl/journal balanced entry in period {PERIOD} is 201",
            status == 201,
            f"got {status} {body!r}",
        )
        check(
            "POST /gl/journal reply carries transaction_id",
            has_fields(body, ["transaction_id"]),
            f"body {body!r}",
        )

        unbalanced = {
            "period": PERIOD,
            "memo": "contract test",
            "entries": [
                {"account": debit_id, "side": "debit", "amount": "1.00"},
                {"account": credit_id, "side": "credit", "amount": "2.00"},
            ],
        }
        status, body = call("POST", "/gl/journal", accountant, unbalanced)
        check("POST /gl/journal unbalanced entry is 422", status == 422, f"got {status}")
        check(
            "422 reply is {\"error\": ...}",
            has_fields(body, ["error"]),
            f"body {body!r}",
        )

    # Spec 3.3: 400 for bad input (not JSON), 422 for JSON that does not fit the schema.
    status, body = call("POST", "/gl/journal", accountant, b"not json")
    check("POST /gl/journal body that is not JSON is 400", status == 400, f"got {status}")

    status, body = call("POST", "/gl/journal", accountant, {"period": 7})
    check("POST /gl/journal body with a wrong field type is 422", status == 422, f"got {status}")

    if os.environ.get("TPT_CONTRACT_RATES", "1") != "0":
        check_rates()

    if os.environ.get("TPT_CONTRACT_WMS", "1") != "0":
        check_wms()

    if os.environ.get("TPT_CONTRACT_INV", "1") != "0":
        check_inv()

    # Routes the app reaches through the client (not all in spec 3.3, kept to catch drift).
    status, body = call("GET", "/auth/config")
    check("GET /auth/config is 200 (ask A5)", status == 200, f"got {status}")

    print()
    if failures:
        print(f"{len(failures)} check(s) failed")
        return 1
    print("all contract checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
