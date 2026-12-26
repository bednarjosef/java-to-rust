from functools import reduce
print(reduce(lambda a, b: a * b, [1, 2, 3, 4], 1))
print(reduce(lambda a, b: a + b, range(5)))
