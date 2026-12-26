import heapq


class Task:
    def __init__(self, priority, name):
        self.priority = priority
        self.name = name

    def __lt__(self, other):
        return self.priority < other.priority


class Job(Task):
    def __lt__(self, other):
        return (-self.priority, self.name) < (-other.priority, other.name)


tasks = [Task(3, "c"), Task(1, "a"), Task(2, "b")]
print([t.name for t in sorted(tasks)], min(tasks).name)
heap = []
for t in tasks:
    heapq.heappush(heap, t)
print(heapq.heappop(heap).name, len(heap))
jobs = sorted([Job(1, "z"), Job(2, "b"), Job(2, "a")], reverse=True)
print(" ".join(j.name for j in jobs))
