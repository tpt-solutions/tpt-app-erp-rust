# Payables (ap)

Crate: tpt-app-erp-ap      Wave: 2      Server: new vertical
Asks: A13                  Status: server built (tpt-erp-rust ap crate); app crate not started

## 1. Purpose and personas
Record vendor bills, approve them, and pay them, with a check against the purchase order and receipt.
Reuses the document-lines pattern from `ar`.

- AP clerk: enters bills, matches them to orders.
- Approver: approves bills. Must be a different person from the entrant.
- Treasurer: schedules and records payments.

## 2. Roles and permissions (PROPOSED)
| Role | View | Enter bill | Approve | Pay | Edit vendor bank details |
|------|------|-----------|---------|-----|---------------------------|
| viewer | yes | no | no | no | no |
| ap_clerk | yes | yes | no | no | request only |
| approver | yes | no | yes (not own) | no | approve change |
| treasurer | yes | no | no | yes | no |
| admin | yes | yes | yes | yes | yes |

## 3. Server contract (all PROPOSED, A13)
| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /ap/vendors | ap_clerk write | CRUD (F1 to F5) | |
| POST | /ap/vendors/{id}/bank-change | ap_clerk | 202 pending change | 422 |
| POST | /ap/vendors/{id}/bank-change/approve | approver | 200 | 403 (same user), 409 |
| CRUD | /ap/bills | ap_clerk while Draft | CRUD | 412 |
| POST | /ap/bills/{id}/submit | ap_clerk | 200 | 409, 422 |
| POST | /ap/bills/{id}/approve | approver | 200 (ledger posted) | 403 (own bill), 409 |
| POST | /ap/bills/{id}/reject | approver | 200 | 409 |
| POST | /ap/payments | treasurer | 201 payment | 409, 422 |
| GET | /ap/bills/{id}/match | viewer and up | `{po, receipt, variances:[...]}` | 404 |
| GET | /ap/ageing | viewer and up | buckets | |

Bill body mirrors the `ar` invoice with `vendor`, `vendor_ref`, `date`, `due`, `lines`, and an optional `po` id.
Totals are server-computed `Money` objects.

## 4. Entities, money and state machines
- Vendor: id, name, terms, tax id, bank account (stored server side; the app shows the last four characters only), active.
- Bill: header and lines, `status`. Payment: bills paid, amount, method, date.
- Bill status: `Draft => PendingApproval`, `PendingApproval => Approved`, `PendingApproval => Rejected`,
  `Rejected => Draft`, `Approved => PartiallyPaid`, `Approved => Paid`, `PartiallyPaid => Paid`, `Draft => Cancelled`.
- Three-way match: bill lines against PO lines and receipt lines; variances beyond a tolerance block approval.

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /ap/bills | Bill table (K1, K2, K6) | SignedIn |
| /ap/bills/:id | Bill detail with its match panel (K9, K10); the match is the server's three-way match, and a variance blocks approval | SignedIn |
| /ap/bank-changes | Bank-change queue: pending changes to approve, and the audit history (`bank_changes.rs`) | approver, admin |
| /ap/bills/:id/edit, /ap/bills/new | Bill editor: lines and actions | ap_clerk, admin |
| /ap/approvals | Approval queue | approver, admin |
| /ap/payments/new | Pay bills (K1 select, K4) | treasurer, admin |
| /ap/vendors | Vendors | SignedIn |
| /ap/ageing | Ageing | SignedIn |

## 6. Flows and validation
Enter bill (optionally from a PO), submit for approval, approver reviews with the match panel,
treasurer pays. Changing a vendor's bank details needs a second person.

| Rule | Client | Server |
|------|--------|--------|
| Approver is not the entrant | hide approve on own bills | 403 |
| Payment not above open amount | warn | 409 |
| Duplicate vendor invoice number | warn | 409 |
| Match tolerance | display variances | block approval, 409 |

Double submit: disable approve and pay in flight. Payment batches are never auto-retried.

## 7. Cross-domain links
- Posting (server): approve Dr Expense or Goods received not invoiced, Dr Tax receivable, Cr Accounts payable.
  Payment Dr Accounts payable, Cr Bank.
- Links: `proc` orders and receipts, `inv` receipts, `gl` accounts, `fa` (a bill line can create an asset).

## 8. Module layout
`tpt-app-erp-ap`: `lib.rs`, `api.rs`, `bills.rs`, `vendors.rs`, `approvals.rs`, `payments.rs`, `match_view.rs`. Message type
`ApMsg`. Nav: Bills, Approvals (approver), Payments (treasurer), Vendors.

## 9. Template notes
Must stay: segregation of duties display, bank detail masking, second-person bank change, no auto-retry
of payments. May change: bill fields, approval thresholds shown, match tolerance display, vendor fields.

## 10. Tests and acceptance
Screens: own-bill approve hidden, forbidden pay for a clerk, masked bank field. Contract: bill to payment,
and the 403 for self-approval. Acceptance: bill entered, approved by another user, paid, ageing updates.

## 11. Risks, legal notes and open questions
- Payment fraud: vendor bank-detail changes are the usual attack. Keep the two-person rule and an audit view.
- Bank file formats (ACH, SEPA) are produced on the server; this app does not generate payment files.
- Withholding and tax reporting rules vary by country; the server handles them.
- Open: does the server enforce segregation of duties? A13 must require it.
