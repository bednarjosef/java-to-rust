s = "Hello, World"
print(s.lower().count("l"), s.find("o"), s.rfind("o"), s.replace("l", "L", 1), s.startswith(("He", "x")), s.swapcase())
print(s.center(20, "*"), s.ljust(15) + "|", s.rjust(15), s.zfill(15), s.partition(", "), s.rpartition("o"))
print("a,b,,c".split(","), "a b  c".split(), "x=1=2".split("=", 1), "a-b-c".rsplit("-", 1), "abc".isalpha(), "12".isdigit(), "a1".isalnum())
print("|".join(sorted(set("banana"))), "%d items, %.2f, %s" % (3, 1.5, "x"), "tab\there".expandtabs(4))
print(ord("a"), chr(98), "ab" < "b", "x" * 3, "é".upper(), "title case".title(), s[1:5], s[-1], s[::2])
