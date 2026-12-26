"""Shortest paths, searches and orders in graphs."""
import heapq
from collections import deque

ROADS = [
    ("Prague", "Brno", 205),
    ("Prague", "Plzen", 94),
    ("Prague", "Liberec", 110),
    ("Brno", "Ostrava", 170),
    ("Brno", "Olomouc", 80),
    ("Olomouc", "Ostrava", 97),
    ("Plzen", "Cheb", 105),
]


def build(roads):
    graph = {}
    for a, b, km in roads:
        graph.setdefault(a, {})[b] = km
        graph.setdefault(b, {})[a] = km
    return graph


def dijkstra(graph, start):
    dist = {start: 0}
    prev = {}
    heap = [(0, start)]
    while heap:
        d, node = heapq.heappop(heap)
        if d > dist[node]:
            continue
        for other, km in graph[node].items():
            new = d + km
            if other not in dist or new < dist[other]:
                dist[other] = new
                prev[other] = node
                heapq.heappush(heap, (new, other))
    return dist, prev


def path_to(prev, end):
    path = [end]
    while path[-1] in prev:
        path.append(prev[path[-1]])
    path.reverse()
    return path


def bfs(graph, start):
    seen = {start}
    queue = deque([start])
    while queue:
        node = queue.popleft()
        yield node
        for other in sorted(graph[node]):
            if other not in seen:
                seen.add(other)
                queue.append(other)


def dfs(graph, node, seen=None):
    if seen is None:
        seen = set()
    seen.add(node)
    for other in sorted(graph[node]):
        if other not in seen:
            dfs(graph, other, seen)
    return seen


def topological(tasks):
    order = []
    done = set()

    def visit(name):
        if name in done:
            return
        done.add(name)
        for needed in tasks[name]:
            visit(needed)
        order.append(name)

    for name in tasks:
        visit(name)
    return order


def main():
    graph = build(ROADS)
    dist, prev = dijkstra(graph, "Prague")
    for city, km in sorted(dist.items(), key=lambda kv: kv[1]):
        print(f"{city:10}{km:5} km  via {' > '.join(path_to(prev, city))}")
    print("bfs:", list(bfs(graph, "Cheb")))
    print("reached:", len(dfs(graph, "Brno")))
    for i, city in enumerate(bfs(graph, "Ostrava"), start=1):
        if i > 3:
            break
        print(i, city)
    tasks = {"shoes": ["socks", "trousers"], "socks": [], "trousers": ["underwear"], "underwear": [], "jacket": ["shirt"],
             "shirt": []}
    print(topological(tasks))
    farthest = max(dist, key=dist.get)
    print("farthest is", farthest, dist[farthest])


main()
