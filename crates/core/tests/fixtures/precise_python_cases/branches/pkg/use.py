try:
    from pkg.fast import f
except ImportError:
    from pkg.slow import f

if f() > 1:
    from pkg.fast import g
else:
    from pkg.slow import g


def run() -> int:
    return f()


def other() -> int:
    return g()
