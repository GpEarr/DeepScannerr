from abc import ABC, abstractmethod
from typing import Protocol, Callable, Optional, TypeVar, Union, overload
import functools


class Runner(Protocol):
    def go(self) -> None: ...


class Base(ABC):
    handler: Callable[[], None]

    @abstractmethod
    def work(self) -> int: ...

    def start(self) -> int:
        return self.work()

    def _run(self) -> None:
        pass

    run = _run


class Mixin:
    def mixed(self) -> int:
        return 1


class Left(Mixin, Base):
    def work(self) -> int:
        return 1


class Right(Base):
    def work(self) -> int:
        return 2

    def mixed(self) -> int:
        return 3


B = TypeVar("B", bound=Base)


def through_protocol(r: Runner) -> None:
    r.go()


def through_union(x: Union[Left, Right]) -> None:
    x.work()


def through_optional(x: Optional[Left]) -> None:
    if x is not None:
        x.work()


def through_typevar(x: B) -> B:
    x.work()
    return x


def through_type(k: type[Base]) -> None:
    k().start()


def handler_attr(b: Base) -> None:
    b.handler()
    b.run()


@functools.singledispatch
def show(x: object) -> str:
    return "x"


@show.register
def _(x: int) -> str:
    return "i"


def use_show() -> None:
    show(1)


class Props:
    @property
    def value(self) -> int:
        return 1

    @value.setter
    def value(self, v: int) -> None:
        pass

    def __call__(self) -> int:
        return self.value

    def __add__(self, other: "Props") -> "Props":
        return self


def use_props(p: Props) -> int:
    q = p + p
    return p()
