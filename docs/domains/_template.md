# Domain doc template

Every `docs/domains/<id>.md` has this header block and these eleven headings, in this order. A
script checks the headings (see the verification step in the plan).

```
# <Domain name> (<id>)

Crate: tpt-app-erp-<id>      Wave: <n>      Server: <ready | engine only | new vertical>
Asks: <A-numbers>            Status: design draft
```

## 1. Purpose and personas
What the domain is for, in two or three sentences. Then two to four personas: who they are, what
they do daily, what must never go wrong for them.

## 2. Roles and permissions
A table: role against each action. Mark each role name VERIFIED (cite file and line) or PROPOSED.

## 3. Server contract
One table per route group. Columns: method, path, roles, success, errors, status. Status is
VERIFIED (cite file and line), PROPOSED (with an ask id), or TO CONFIRM. Give request and response
bodies for every workflow route. Master data may point to the CRUD contract in the README (F1 to
F5) and list only its entities and filter fields.

## 4. Entities, money and state machines
Each entity: fields, types, and which are `Money` objects, bare decimal strings, or integers. Each
state machine: states and the allowed transitions, as `From => To` lines.

## 5. Screens
A route table: path, screen, access rule. Then one line per screen on its states: loading, empty,
error, forbidden. Use the shared-kit names (K1 to K14) for the parts.

## 6. Flows and validation
The main flows, step by step. A table of rules: what the client checks (advisory) and what the
server decides (authoritative). Idempotency and double-submit handling.

## 7. Cross-domain links
Inbound and outbound links by route path. Which posting goes to the ledger, with debits and
credits named.

## 8. Module layout
Crate name, file list, the module's message type, and the `Module` implementation: nav links with
access, and screens.

## 9. Template notes
Two lists: "must stay" (guards, error mapping, money rules) and "may change" (labels, extra
fields, screens, local rules).

## 10. Tests and acceptance
Unit tests, screen (Harness) tests, accessibility, and the contract test. Acceptance criteria
that must pass before the domain counts as built.

## 11. Risks, legal notes and open questions
Regulatory limits the app will not cross, licence checks, assumptions to validate, and open
questions for the server team or the owner.
