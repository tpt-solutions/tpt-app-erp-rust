#!/usr/bin/env python3
"""Check the VERIFIED citations in the domain docs against the server source.

The gl, oms, pos and tms docs cite server code as `file.rs:NNN` or `:NNN` after a file name. This script
finds each citation, opens the server file, and prints the line it points at, so a reviewer can see whether it
still names the route or type the doc claims. A citation whose file is missing, or whose line is past the end of
the file, is reported as unresolved and the script exits 1.

Usage:
    python scripts/cite-check.py [path/to/tpt-erp-rust]

The default server path is ../tpt-erp-rust, the sibling checkout the nightly job also uses.
"""

import os
import re
import sys

DOMAINS = ["gl", "oms", "pos", "tms"]
HERE = os.path.dirname(os.path.abspath(__file__))
DOCS = os.path.join(HERE, "..", "docs", "domains")


def main() -> int:
    server = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "..", "..", "tpt-erp-rust"))
    if not os.path.isdir(os.path.join(server, "examples")):
        print(f"no tpt-erp-rust checkout at {server}", file=sys.stderr)
        return 2
    total = 0
    unresolved = 0
    for domain in DOMAINS:
        src_dir = os.path.join(server, "examples", domain, "src")
        with open(os.path.join(DOCS, domain + ".md"), encoding="utf-8") as handle:
            for number, line in enumerate(handle, 1):
                if "VERIFIED" not in line:
                    continue
                last_file = None
                for token in re.finditer(r"([\w/.-]+\.rs)(?::(\d+))?|`:(\d+)`", line):
                    if token.group(1):
                        last_file = token.group(1)
                        ref = token.group(2)
                    else:
                        ref = token.group(3)
                    if not ref or not last_file:
                        continue
                    total += 1
                    path = os.path.join(server, last_file) if "/" in last_file else os.path.join(src_dir, last_file)
                    where = f"{domain}.md:{number}"
                    if not os.path.isfile(path):
                        unresolved += 1
                        print(f"{where} missing file {last_file}")
                        continue
                    with open(path, encoding="utf-8") as source:
                        lines = source.read().splitlines()
                    index = int(ref) - 1
                    if index >= len(lines):
                        unresolved += 1
                        print(f"{where} line {ref} is past the end of {last_file}")
                        continue
                    shown = lines[index].strip()[:110]
                    print(f"{where} {os.path.relpath(path, server)}:{ref} | {shown}")
    print(f"checked {total} citation(s); {unresolved} unresolved")
    return 1 if unresolved else 0


if __name__ == "__main__":
    sys.exit(main())
