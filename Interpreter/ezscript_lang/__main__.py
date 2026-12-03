"""`python -m ezscript_lang <file.ez>` entry point."""

import sys

from .interpreter import run_file


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    if len(argv) != 1:
        print("Usage: python -m ezscript_lang <file.ez>", file=sys.stderr)
        sys.exit(1)
    run_file(argv[0])


if __name__ == "__main__":
    main()
