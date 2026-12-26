class V:
    def __init__(self, x):
        self.x = x

    def __mul__(self, k):
        return V(self.x * k)

    __rmul__ = __mul__


a = V(1)
print((2 * a).x)
