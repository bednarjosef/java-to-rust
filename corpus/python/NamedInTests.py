import re
for line in ["k=v", "no", "a=1"]:
    if (m := re.match(r"(\w+)=(\w+)", line)):
        k, v = m.groups()
        print(k, v)
    else:
        print("none")
n = 27
steps = 0
while n != 1:
    n = n // 2 if n % 2 == 0 else 3 * n + 1
    steps += 1
else:
    print("end", steps)
