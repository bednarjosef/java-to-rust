import heapq
import operator
from functools import reduce
from itertools import count, cycle, islice
from math import factorial, prod

words = ["pear", "fig", "banana", "kiwi"]
print(heapq.nlargest(2, words, key=len), heapq.nsmallest(2, [5, 1, 4]))
print(factorial(10), prod([2, 3, 4]), prod([0.5, 4.0]), reduce(operator.mul, [2, 5, 7]), reduce(lambda a, w: a + len(w), words, 0))
for i, w in zip(count(1), words):
    print(i, w)
for w, c in zip(words, cycle("ab")):
    print(w, c)
for n in count(3, 4):
    if n > 12:
        break
    print(n)
print(list(islice(words, 1, 3)))
