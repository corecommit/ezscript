#!/usr/bin/env python3
"""Generate the Zed snippet file from the VS Code extension's snippets.

The snippet JSON format is the same for both editors, except that VS Code
supports choice placeholders like `${4|true,false|}`, which Zed does not.
Those are converted to plain placeholders that use the first choice as the
default value.

Usage: python3 scripts/make-zed-snippets.py   (from the repository root)
"""

import json
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
SRC = REPO / "Extension" / "snippets" / "ezscript.json"
DST = REPO / "Zed" / "snippets" / "ezscript.json"

CHOICE_RE = re.compile(r"\$\{(\d+)\|([^|}]*)\|\}")


def convert_choice(match: re.Match) -> str:
    number, options = match.group(1), match.group(2)
    first = options.split(",")[0] if options else ""
    return "${" + number + ":" + first + "}"


def main() -> int:
    with open(SRC, encoding="utf-8") as fh:
        snippets = json.load(fh)

    converted = 0
    out = {}
    for name, snippet in snippets.items():
        body = snippet.get("body", [])
        if isinstance(body, str):
            body = [body]
        new_body = []
        for line in body:
            line2, n = CHOICE_RE.subn(convert_choice, line)
            converted += n
            new_body.append(line2)
        entry = {"body": new_body}
        if "prefix" in snippet:
            entry["prefix"] = snippet["prefix"]
        if "description" in snippet and snippet["description"]:
            entry["description"] = snippet["description"]
        out[name] = entry

    with open(DST, "w", encoding="utf-8") as fh:
        json.dump(out, fh, indent=2, ensure_ascii=False)
        fh.write("\n")

    print(f"wrote {DST}: {len(out)} snippets, {converted} choice placeholders converted")
    return 0


if __name__ == "__main__":
    sys.exit(main())
