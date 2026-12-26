from itertools import accumulate, islice, count, zip_longest, cycle, repeat, takewhile, dropwhile
print(list(accumulate([1, 2, 3, 4])))
print(list(islice(count(10, 5), 3)))
for a, b in zip_longest([1, 2, 3], [4, 5], fillvalue=0):
    print(a, b)
print(list(takewhile(lambda x: x < 3, [1, 2, 3, 1])), list(dropwhile(lambda x: x < 3, [1, 2, 3, 1])))
print(list(repeat("x", 3)))
