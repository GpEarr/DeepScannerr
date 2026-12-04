from typing import Self


class Mixin:
    def mixed(self) -> int:
        return 1


class Base:
    def __init__(self) -> None:
        pass

    @classmethod
    def build(cls) -> "Base":
        return cls()

    def me(self) -> Self:
        return self

    def hook(self) -> None:
        pass


class Left(Mixin, Base):
    def __init__(self) -> None:
        super().__init__()

    def hook(self) -> None:
        pass


class Right(Base):
    def mixed(self) -> int:
        return 2


def use(l: Left, r: Right, k: type[Base]) -> None:
    l.mixed()
    r.mixed()
    l.me().hook()
    k()
    Base.build()
    Left.build()


try:
    from json import loads as decode
except ImportError:
    def decode(s):
        return s


def use_decode() -> None:
    decode("1")
