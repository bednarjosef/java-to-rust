def counter():
    n = 0
    def inc(by=1):
        nonlocal n
        n += by
        return n
    return inc
c = counter()
c(); c(5)
print(c())
fs = [lambda x, k=k: x * k for k in range(3)]
print([f(10) for f in fs])
