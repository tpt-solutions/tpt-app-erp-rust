# Property and real estate (re)

Crate: tpt-app-erp-re      Wave: 5      Server: new vertical
Asks: A23                  Status: server built (tpt-erp-rust property crate, 4a7bd17); app crate not started

Rate cards (ask A34, `docs/domains/rates.md`): late fee, interest. Planned; the server holds the cards, the app shows the computed amounts.


## 1. Purpose and personas
Manage rental property: properties, units, leases, rent charges, tenant payments and maintenance
requests. It is a landlord and agent tool for ordinary leases.

- Property manager: leases, charges, move-in and move-out.
- Bookkeeper: posts receipts and reconciles.
- Owner: reads income, arrears and vacancy.

## 2. Roles and permissions (PROPOSED)
| Role | View | Manage leases | Charge and receive rent | Maintenance requests | Owner reports |
|------|------|---------------|-------------------------|----------------------|---------------|
| viewer | yes | no | no | no | no |
| property_manager | yes | yes | yes | yes | yes |
| bookkeeper | yes | no | yes | no | yes |
| owner | own properties | no | no | no | yes |
| admin | yes | yes | yes | yes | yes |

## 3. Server contract (all PROPOSED, A23)
| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /re/properties, /re/units, /re/tenants | property_manager write | CRUD (F1 to F5) | |
| CRUD | /re/leases | property_manager | CRUD | 412 |
| POST | /re/leases/{id}/activate, /terminate, /renew | property_manager | 200 | 409, 422 |
| POST | /re/charge-runs | property_manager | 202 run; charges created | 409 |
| POST | /re/leases/{id}/payments | bookkeeper | 201 | 409, 422 |
| GET | /re/leases/{id}/ledger | viewer and up | charges, payments, balance (`Money`) | |
| GET | /re/arrears | viewer and up | list | |
| CRUD | /re/maintenance | property manager or admin (the server's `MANAGE_ROLES`); tenants do not raise requests in v1 | CRUD | |

Tenants raising requests themselves needs a customer-facing sign-in, which the v1 app does not have (the same point as rent.md section 11). It is a later change, not a v1 role.
| GET | /re/owners/{id}/statement | owner, manager | 200 | 404 |

## 4. Entities, money and state machines
- Property, unit, tenant (personal data), lease (unit, tenant, start, end, rent as `Money`, deposit as `Money`, schedule).
- Lease: `Draft => Active`, `Active => Renewed`, `Active => Terminated`, `Active => Expired`, `Draft => Cancelled`.
- Deposits are held in a liability account; the app shows the held amount, never moves it directly.
- Late fees are computed from a rate card on the server. No local arithmetic.

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /re/properties | Property and unit table (K1, K2) | SignedIn |
| /re/leases | Lease table (K1, K6) | SignedIn |
| /re/leases/:id | Lease ledger and actions (K10) | SignedIn |
| /re/arrears | Arrears: leases whose charges exceed payments, with the balance owed | viewer, property_manager, bookkeeper, admin |
| /re/owners/:id/statement | Owner statement: properties, rent charged, received and balance owed (the server limits an owner to their own) | owner, property_manager, bookkeeper, admin |
| /re/occupancy | Occupancy calendar (K13), built from units and leases (`occupancy.rs`) | viewer, property_manager, bookkeeper, admin |
| /re/maintenance | Requests | SignedIn |

## 6. Flows and validation
Activate a lease, run monthly charges, receive payments, terminate with a deposit statement.

| Rule | Client | Server |
|------|--------|--------|
| No overlapping leases on a unit | warn from calendar | 409 |
| Payment applies to oldest charge first (policy) | display | server |
| Edit active lease terms | require renewal | 409 |

## 7. Cross-domain links
- Posting (server): charge Dr Tenant receivable, Cr Rental income; payment Dr Bank, Cr Receivable; deposit Dr Bank, Cr Deposits held.
- Links: `cmms` for maintenance, `ar` shares the receivable account, `ap` owner payouts.

## 8. Module layout
`tpt-app-erp-re`: `lib.rs`, `api.rs`, `properties.rs`, `leases.rs`, `ledger.rs`, `arrears.rs`. Message type `ReMsg`. Uses K13.

## 9. Template notes
Must stay: server charge runs, deposit handling, overlap check. May change: property types, charge types, statement layout, regional terms (tenant, lessee).

## 10. Tests and acceptance
Screens: overlap error, terminated lease read-only. Contract: lease to charge run to payment. Acceptance: tenant ledger balance matches server after a run and a payment.

## 11. Risks, legal notes and open questions
- Landlord-tenant law (deposit handling, notice periods, rent control, eviction) is jurisdiction-specific and strict. The app does not issue legal notices or decide fees.
- Trust accounting for client money is regulated in many places; the server must keep it separate. The app shows balances only.
- Tenant data is personal data.
