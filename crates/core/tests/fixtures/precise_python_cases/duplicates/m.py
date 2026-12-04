def f():
    return 1


def f():
    return 2


def g():
    f()


class D:
    def m(self):
        return 1

    def m(self):
        return 2


def use2(d: D):
    d.m()
