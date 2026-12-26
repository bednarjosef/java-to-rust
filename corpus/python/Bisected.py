import bisect
xs = [1, 3, 5, 7]
bisect.insort(xs, 4)
print(xs, bisect.bisect_left(xs, 5), bisect.bisect(xs, 5), bisect.bisect_right(xs, 0))
