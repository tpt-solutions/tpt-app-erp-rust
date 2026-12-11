#!/usr/bin/env python3
"""Route check: compares each declared resource with the server's route tables.

For every resource in the domain manifest, the server must have the routes the resource's `served`
flags and its create, actions and fields say it needs:

- create: `POST {api}`, when the resource can be created;
- list: `GET {api}`, when `served.list` and the resource has columns;
- detail: `GET {api}/{id}`, when `served.detail` and the resource has columns;
- save: `PUT {api}/{id}`, when `served.save` and the resource has fields;
- each action: `POST {api}/{id}/{action}`.

The server's routes come from the `.route("...", ...)` calls in `examples/<module>/src`, and from
`#[tpt_api(entity = X, path = "...")]` CRUD entities, which serve GET and POST on the collection and
GET, PUT and DELETE on one record. A module with a different server directory is named in
SERVER_DIR.

Usage (the manifest comes from the Rust test; see scripts/domain-contract-test.py):

    TPT_DOMAIN_MANIFEST=manifest.json cargo test --all-features --test domain_modules \
        write_the_domain_manifest_when_asked
    python scripts/route-check.py manifest.json path/to/tpt-erp-rust/examples

Standard library only. Exit status is 0 when every declared route exists, 1 otherwise.
"""

import glob
import json
import os
import re
import sys

# Modules whose server crate directory has another name.
SERVER_DIR = {"con": "construction", "re": "property"}


def read_rs(directory):
    out = []
    for path in glob.glob(os.path.join(directory, "src", "**", "*.rs"), recursive=True):
        with open(path, encoding="utf-8") as handle:
            out.append(handle.read())
    return out


def norm(path):
    """Collapse parameter names so `/jobs/{id}` and `/jobs/{job}` compare equal."""
    return re.sub(r"\{[^}]*\}", "{}", path).rstrip("/") or "/"


def server_routes(examples, module):
    """Map each normalised path relative to the module prefix to the verbs the server serves."""
    directory = os.path.join(examples, SERVER_DIR.get(module, module))
    table = {}
    for text in read_rs(directory):
        for match in re.finditer(r'\.route\(\s*"([^"]+)"\s*,', text):
            end = len(text)
            for stop in (".route(", ".with_state(", ";"):
                found = text.find(stop, match.end())
                if found != -1:
                    end = min(end, found)
            verbs = set(re.findall(r"\b(get|post|put|delete|patch)\(", text[match.end():end]))
            table.setdefault(norm(match.group(1)), set()).update(verbs)
        for match in re.finditer(
            r'#\[tpt_api\(\s*entity\s*=\s*\w+\s*,\s*path\s*=\s*"([^"]+)"', text
        ):
            base = norm(match.group(1))
            table.setdefault(base, set()).update({"get", "post"})
            table.setdefault(norm(base + "/{}"), set()).update({"get", "put", "delete"})
    return table


def relative(api, module):
    """The manifest path `/ap/payments` as the server writes it inside the module: `/payments`."""
    prefix = "/" + module
    if api == prefix:
        return "/"
    if api.startswith(prefix + "/"):
        return api[len(prefix):]
    return api


def main(argv):
    if len(argv) != 3:
        print(__doc__)
        return 2
    with open(argv[1], encoding="utf-8") as handle:
        manifest = json.load(handle)
    examples = argv[2]
    tables = {}
    missing = []
    for resource in manifest:
        module = resource["module"]
        if module not in tables:
            tables[module] = server_routes(examples, module)
        table = tables[module]
        served = resource["served"]
        base = norm(relative(resource["api"], module))
        item = norm(base + "/{}")

        def has(path, verb):
            return verb in table.get(path, set())

        if resource["can_create"] and not has(base, "post"):
            missing.append(f"{module} create POST {resource['api']}")
        if served["list"] and resource["browsable"] and not has(base, "get"):
            missing.append(f"{module} list GET {resource['api']}")
        if served["detail"] and resource["browsable"] and not has(item, "get"):
            missing.append(f"{module} detail GET {resource['api']}/{{id}}")
        if served["save"] and resource["fields"] and not has(item, "put"):
            missing.append(f"{module} save PUT {resource['api']}/{{id}}")
        for action in resource["actions"]:
            path = norm(base + "/{}/" + action["path"])
            if not has(path, "post"):
                missing.append(f"{module} action POST {resource['api']}/{{id}}/{action['path']}")

    if missing:
        print("\n".join(missing))
        print(f"{len(missing)} missing route(s) across {len(manifest)} resources")
        return 1
    print(f"no missing routes across {len(manifest)} resources")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
