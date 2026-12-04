from pkg.mod import run


def helper() -> int:
    return 1


def main() -> int:
    run()
    return helper()
