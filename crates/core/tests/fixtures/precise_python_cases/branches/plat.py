import sys

if sys.platform == "win32":
    def helper() -> int:
        return 1
else:
    def helper() -> int:
        return 2


def run() -> int:
    return helper()
