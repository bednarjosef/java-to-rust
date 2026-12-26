from datetime import date, timedelta
d = date(2024, 2, 28)
for i in range(3):
    e = d + timedelta(days=i)
    print(e, e.weekday(), e.isoformat(), e.strftime("%d.%m.%Y"))
print((date(2024, 12, 25) - d).days)
