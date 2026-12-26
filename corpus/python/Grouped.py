from itertools import groupby
words = ["apple", "avocado", "bean", "cherry", "corn"]
for k, g in groupby(words, key=lambda w: w[0]):
    print(k, list(g))
print([(k, len(list(g))) for k, g in groupby("aaabbc")])
