def shared() -> int:
    return 1


def again() -> int:
    return shared()
