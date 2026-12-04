from unknownlib import Base as Unknown


class B:
    def __init__(self) -> None:
        self.size = 0

    def m(self) -> int:
        return 1


class C(Unknown, B):
    pass


def use(c: C) -> int:
    return c.m()


def make() -> C:
    return C()
