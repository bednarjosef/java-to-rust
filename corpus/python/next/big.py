import math
def fact(n):
    return 1 if n < 2 else n * fact(n - 1)
print(fact(30), 2 ** 100, math.factorial(25), len(str(3 ** 200)))
a, b = 0, 1
for _ in range(150):
    a, b = b, a + b
print(a)
