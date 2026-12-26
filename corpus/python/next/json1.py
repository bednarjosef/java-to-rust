import json
data = {"a": 1, "b": [1, 2, 3], "c": {"x": None}}
print(json.dumps(data))
back = json.loads('{"name": "x", "tags": ["a", "b"], "n": 3}')
print(back["name"], back["n"] + 1, [t.upper() for t in back["tags"]])
