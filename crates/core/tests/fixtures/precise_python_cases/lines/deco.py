import functools
def d(fn):
    return fn

@d
@functools.lru_cache
def f(x: int) -> int:
    return f(x)

class C:
    @property
    def p(self) -> int:
        return 1
    @p.setter
    def p(self, v: int) -> None:
        pass
    def use(self):
        return self.p

def g():
    f(1)
    d(g)()
