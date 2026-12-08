import types


def helper() -> int:
    return 2


def run() -> int:
    return types.make() + helper()
