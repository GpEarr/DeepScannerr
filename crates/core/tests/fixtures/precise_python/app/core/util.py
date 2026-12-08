import os
import requests
from .shapes import Square, Shape, conv, apply

def helper() -> int:
    return 1

def twice(x: int) -> int:
    return x * 2

def run(s: Shape):
    s.area()
    s.describe()
    q = Square(2.0)
    q.area()
    Shape.unit()
    Shape.zero()
    conv(1)
    apply(twice)
    requests.get("x").json()
    if os.name == "nt":
        helper()
    import sys
    if sys.platform == "win32":
        helper()
    def inner():
        return helper()
    return [helper() for _ in range(2)]

def untyped(a, b):
    a.area()
    x = untyped(1, 2)
    x.foo()
    return helper()
