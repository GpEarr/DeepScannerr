import importlib
import sys
from typing import TYPE_CHECKING, NoReturn
from dataclasses import dataclass

import missing_package
from missing_package import tool
from missing_package import Widget as W

if TYPE_CHECKING:
    from lib.base import Base


def tool() -> None:  # same name as the import above
    pass


def helper() -> None:
    pass


def untyped(a):
    a.helper()
    r = make()
    r.helper()
    return a


def make():
    return object()


def ignored(x: int) -> None:
    y = x.nothing()  # type: ignore
    y.helper()


def missing() -> None:
    tool()
    W()
    missing_package.helper()


def dynamic(obj: object, name: str) -> None:
    getattr(obj, name)()
    globals()[name]()
    eval("helper()")
    importlib.import_module(name).helper()


class Lazy:
    def __getattr__(self, name: str) -> object:
        return helper


def use_lazy(l: Lazy) -> None:
    l.helper()


def die() -> NoReturn:
    raise SystemExit


def branches() -> None:
    if sys.version_info < (3, 8):
        helper()
    if sys.platform == "win32":
        helper()
    if TYPE_CHECKING:
        pass
    else:
        helper()
    die()
    helper()


@dataclass
class Point:
    x: int


def use_point() -> Point:
    return Point(1)


try:
    from json import loads as decode
except ImportError:
    def decode(s):
        return s


def use_decode() -> None:
    decode("1")


g = helper


def use_alias() -> None:
    g()
