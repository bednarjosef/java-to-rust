"""Summarises a web server's log: requests per path, errors, the slowest calls."""
import re
from collections import Counter, defaultdict

LOG = """\
2024-03-01 09:00:01 INFO GET /index.html 200 12ms
2024-03-01 09:00:03 INFO GET /style.css 200 3ms
2024-03-01 09:01:10 WARN GET /old-page 301 7ms
2024-03-01 09:01:55 INFO POST /login 200 85ms
2024-03-01 09:02:12 ERROR GET /report 500 1203ms
2024-03-01 09:02:40 INFO GET /index.html 200 11ms
this line is broken
2024-03-01 10:15:00 ERROR POST /login 401 40ms
2024-03-01 10:15:09 INFO GET /report 200 950ms
2024-03-01 10:16:31 INFO GET /index.html 304 2ms
"""

LINE = re.compile(r"(\d{4}-\d\d-\d\d) (\d\d):(\d\d):(\d\d) (\w+) (GET|POST) (\S+) (\d{3}) (\d+)ms")


class Entry:
    def __init__(self, date, hour, level, method, path, status, ms):
        self.date = date
        self.hour = hour
        self.level = level
        self.method = method
        self.path = path
        self.status = status
        self.ms = ms

    @property
    def failed(self):
        return self.status >= 400


def parse(text):
    entries = []
    skipped = 0
    for line in text.splitlines():
        m = LINE.match(line)
        if not m:
            skipped += 1
            continue
        date, hour, _, _, level, method, path, status, ms = m.groups()
        entries.append(Entry(date, int(hour), level, method, path, int(status), int(ms)))
    return entries, skipped


def average(values):
    if not values:
        return 0
    return sum(values) / len(values)


def bar(n, width=20, char="#"):
    return char * min(n, width)


def report(entries):
    paths = Counter(e.path for e in entries)
    print("Requests per path")
    for path, n in sorted(paths.items(), key=lambda item: (-item[1], item[0])):
        print(f"  {path:<14} {n:>3} {bar(n)}")

    by_hour = defaultdict(list)
    for e in entries:
        by_hour[e.hour].append(e.ms)
    print("Average time per hour")
    for hour in sorted(by_hour):
        times = by_hour[hour]
        print(f"  {hour:02d}:00  {average(times):8.2f} ms  max {max(times)} ms")

    failures = [e for e in entries if e.failed]
    print(f"{len(failures)} failures ({100 * len(failures) / len(entries):.1f}%)")
    for e in failures:
        print("  %s %s -> %d" % (e.method, e.path, e.status))

    slowest = sorted(entries, key=lambda e: e.ms, reverse=True)[:3]
    print("Slowest:", ", ".join(f"{e.path} ({e.ms})" for e in slowest))
    levels = {}
    for e in entries:
        levels[e.level] = levels.get(e.level, 0) + 1
    print(levels)


if __name__ == "__main__":
    entries, skipped = parse(LOG)
    print("parsed {} lines, skipped {}".format(len(entries), skipped))
    report(entries)
