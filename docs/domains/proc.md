# Procurement (proc)

Crate: tpt-app-erp-proc      Wave: 2      Server: new vertical
Asks: A14                    Status: server built (tpt-erp-rust proc crate); app crate not started

## 1. Purpose and personas
Request, order and receive what the business buys. Requisition to purchase order to goods receipt.
Bills are handled by `ap`; stock by `inv`.

- Requester: asks for goods or services.
- Buyer: turns requests into purchase orders and chases suppliers.
- Receiver: books deliveries against orders.
- Approver: signs off spend above a limit.

## 2. Roles and permissions (PROPOSED)
| Role | Raise requisition | Create PO | Approve | Receive | View |
|------|-------------------|-----------|---------|---------|------|
| requester | yes | no | no | no | own |
| buyer | yes | yes | no | no | yes |
| approver | no | no | yes | no | yes |
| receiver | no | no | no | yes | yes |
| admin | yes | yes | yes | yes | yes |

## 3. Server contract (all PROPOSED, A14)
| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /proc/suppliers | buyer write | CRUD (F1 to F5) | |
| CRUD | /proc/requisitions | requester own | CRUD | 412 |
| POST | /proc/requisitions/{id}/submit, /approve, /reject | requester, approver | 200 | 403, 409 |
| POST | /proc/requisitions/{id}/to-po | buyer | 201 PO | 409 |
| CRUD | /proc/orders | buyer while Draft | CRUD | 412 |
| POST | /proc/orders/{id}/submit, /approve, /cancel, /close | see states | 200 | 403, 409 |
| POST | /proc/orders/{id}/receipts | receiver | 201 receipt (stock moves posted) | 409 (over-receipt), 422 |
| GET | /proc/orders/{id}/receipts | viewer and up | list | |

PO body: `{"supplier":"<id>","expected":"2026-12-20","lines":[{"item":"<id>","qty":"10","unit_cost":{"amount":"4.00","currency":"USD"}}]}`.
Receipt body: `{"lines":[{"line":1,"qty":"6","lot":"optional"}]}`.

## 4. Entities, money and state machines
- Supplier, Requisition, PO (header and lines), Receipt (lines with received quantities).
- Requisition: `Draft => Submitted`, `Submitted => Approved`, `Submitted => Rejected`, `Approved => Converted`.
- PO: `Draft => Submitted`, `Submitted => Approved`, `Approved => PartiallyReceived`, `PartiallyReceived => Received`,
  `Approved => Received`, `Received => Closed`, `Approved => Cancelled`, `Draft => Cancelled`.
- Costs are `Money` objects. Quantities are decimal strings.

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /proc/requisitions | List and form (K1, K9) | SignedIn |
| /proc/orders | PO table (K1, K2, K6) | SignedIn |
| /proc/orders/:id | PO detail, receipts, bills link (K9, K10) | SignedIn |
| /proc/receive | Receiving screen: open orders with line, quantity and lot entry (keyboard; barcode entry is not built) | receiver, admin |
| /proc/suppliers | Suppliers | buyer, admin |
| /proc/approvals | Approval queue: submitted requisitions, with approve and reject | approver, admin |
| /proc/order-approvals | Approval queue: submitted purchase orders, with approve (the server applies the submitter rule and the approval limit) | buyer, approver, admin |

## 6. Flows and validation
Requisition to PO to receipt. Over-receipt beyond tolerance is refused. Partial receipts are normal.

| Rule | Client | Server |
|------|--------|--------|
| Approval limit | show required approver | 403 |
| Over-receipt | warn | 409 |
| Edit only in Draft | hide edit | 409 |
| Receipt posts stock | display result | server |

Double submit: disable receive in flight; a double receipt would double stock. Send a client reference (A4 pattern).

## 7. Cross-domain links
- Posting (server): receipt Dr Inventory, Cr Goods received not invoiced; `ap` clears it when the bill is approved.
- Links to `/ap/bills` (match), `/inv/items`, `/wms` putaway, `/crm` none.

## 8. Module layout
`tpt-app-erp-proc`: `lib.rs`, `api.rs`, `requisitions.rs`, `orders.rs`, `receiving.rs`, `suppliers.rs`. Message type `ProcMsg`.

## 9. Template notes
Must stay: approval gating display, over-receipt guard, server-posted receipts. May change: fields,
approval thresholds, supplier scoring, requisition forms, receiving layout.

## 10. Tests and acceptance
Screens: partial receipt, over-receipt error, forbidden approve. Contract: requisition to receipt. Acceptance:
raise, approve, convert, receive in two parts, order closes.

## 11. Risks, legal notes and open questions
- Public-sector or regulated purchasing rules (tendering, thresholds) are not modelled. Keep to private business.
- Supplier contact data is personal data in some regions.
- Open: one-time suppliers and blanket orders are out of v1.
