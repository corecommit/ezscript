#!/usr/bin/env python3
"""EzScript interpreter command-line entry point.

The interpreter itself lives in the ezscript_lang package next to this
file; this script only parses the command line, so it stays tiny:

    python ezscript.py <file.ez>

You can also run the package directly:

    python -m ezscript_lang <file.ez>
"""

import sys

from ezscript_lang.interpreter import run_file


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    if len(argv) != 1:
        print("Usage: python ezscript.py <file.ez>", file=sys.stderr)
        sys.exit(1)
    run_file(argv[0])


if __name__ == "__main__":
    main()
