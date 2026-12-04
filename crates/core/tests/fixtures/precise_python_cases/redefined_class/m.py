import os

if os.environ.get("FAST"):
    class Bar:
        def __init__(self) -> None:
            self.x = 1

        def go(self) -> None:
            pass
else:
    class Bar:
        def __init__(self) -> None:
            self.x = 2

        def go(self) -> None:
            pass


def use() -> None:
    b = Bar()
    b.go()


class Holder:
    def go(self) -> None:
        pass


class Holder:
    def go(self) -> None:
        pass


def use2(h: Holder) -> None:
    h.go()
