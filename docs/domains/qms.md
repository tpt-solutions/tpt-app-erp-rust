# Quality and compliance (qms)

Crate: tpt-app-erp-qms      Wave: 3      Server: new vertical
Asks: A15                   Status: server built (tpt-erp-rust qms crate); app crate not started

## 1. Purpose and personas
Keep quality records: inspections, non-conformances, corrective actions, and documents with
approvals. Other domains raise records into `qms` (a defect from `mes`, a failed lot from `brew`).

- Inspector: runs checklists and records results.
- Quality manager: owns non-conformances and corrective actions.
- Auditor: reads records, never edits.

## 2. Roles and permissions (PROPOSED)
| Role | View | Inspect | Raise NC | Close NC and actions | Approve documents |
|------|------|---------|----------|----------------------|------------------|
| auditor | yes | no | no | no | no |
| inspector | yes | yes | yes | no | no |
| quality_manager | yes | yes | yes | yes | yes |
| admin | yes | yes | yes | yes | yes |

## 3. Server contract (all PROPOSED, A15)
| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /qms/checklists | quality_manager write | CRUD (F1 to F5) | |
| CRUD | /qms/inspections | inspector | CRUD; items carry result and note | 412 |
| POST | /qms/inspections/{id}/complete | inspector | 200 pass or fail | 409 |
| CRUD | /qms/nonconformances | inspector raise | CRUD | |
| POST | /qms/nonconformances/{id}/transition | see states | 200 | 403, 409, 422 |
| CRUD | /qms/actions | quality_manager | corrective and preventive actions | |
| CRUD | /qms/documents | quality_manager | controlled documents with revision | |
| POST | /qms/documents/{id}/approve | quality_manager | 200 new revision effective | 409 |
| GET | /qms/trace?lot= | auditor and up | 200 lot history (this vertical's inspections and non-conformances only) | 404 |

## 4. Entities, money and state machines
- Checklist item: id, text, kind (pass or fail, number with limits, text). Inspection: subject (lot, unit, asset), items with results.
- Non-conformance: id, source (`mes`, `brew`, `aqua`, manual), subject, severity, description, disposition.
- NC: `Open => UnderReview`, `UnderReview => ActionRequired`, `ActionRequired => Verified`, `Verified => Closed`, `UnderReview => Closed`.
- Document: `Draft => InReview`, `InReview => Effective`, `Effective => Superseded`.
- Numeric results are decimal strings with limits; cost of quality, if recorded, is a `Money` object.

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /qms/inspections | Inspection table and runner (K1, K3) | SignedIn |
| /qms/nonconformances | NC table (K1, K2, K6) | SignedIn |
| /qms/nonconformances/:id | NC detail, actions, history | SignedIn |
| /qms/documents | Controlled documents | SignedIn |
| /qms/inspections/:id/run | Inspection runner: answers per item (pass or fail, number, text), then complete (`runner.rs`) | inspector, admin |
| /qms/trace | Lot trace (inspections and non-conformances for one subject) | auditor, inspector, quality_manager, admin |

## 6. Flows and validation
Run an inspection against a checklist; failure raises a non-conformance; the manager assigns actions;
verification closes it. Documents have effective revisions, never silent edits.

| Rule | Client | Server |
|------|--------|--------|
| Numeric result within limits | warn, still recordable | server records pass or fail |
| Closing needs verified action | hide close | 409 |
| Document edits create a revision | label | server |
| Records are never deleted | no delete button | 403 |

## 7. Cross-domain links
- Inbound: `mes` defects, `brew` and `aqua` batch failures, `cmms` safety findings, `proc` supplier incidents.
- Outbound: link to the subject by path. No ledger posting; scrap and rework costs post in the source domain.

## 8. Module layout
`tpt-app-erp-qms`: `lib.rs`, `api.rs`, `inspections.rs`, `nc.rs`, `actions.rs`, `documents.rs`, `trace.rs`. Message type `QmsMsg`. Uses K12.

## 9. Template notes
Must stay: no deletion of records, revision control, approval roles. May change: checklist types, NC fields,
severity scales, document categories, trace display.

## 10. Tests and acceptance
Screens: fail inspection raises NC, forbidden close for an inspector. Contract: inspection to NC to closure.
Acceptance: a failed inspection ends in a closed, verified non-conformance with a visible history.

## 11. Risks, legal notes and open questions
- The app does not certify compliance with any standard (ISO, FDA, HACCP). It keeps records the owner can show.
- Electronic signature rules (for example 21 CFR Part 11) need a signed audit trail on the server. Not claimed here.
- Open: cross-domain trace needs each vertical to expose lot ids consistently.
