import sys


def helper() -> int:
    return 1


def old() -> int:
    if sys.version_info < (3, 8):
        return helper()
    return 2


def late() -> int:
    raise SystemExit(1)
    return helper()
