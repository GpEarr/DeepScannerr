import sys

assert sys.platform == "win32"


def helper() -> int:
    return 1


def run() -> int:
    return helper()
