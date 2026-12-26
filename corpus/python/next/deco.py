import functools
def logged(f):
    @functools.wraps(f)
    def inner(*args):
        print("call", f.__name__, args)
        return f(*args)
    return inner
@logged
def add(a, b):
    return a + b
print(add(1, 2))
