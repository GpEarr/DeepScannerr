try:
    import pkg.fast as impl
except ImportError:
    import pkg.slow as impl


def go() -> int:
    return impl.h()
