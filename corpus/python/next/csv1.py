import csv, io
rows = list(csv.reader(io.StringIO("a,b\n1,2\n3,\"x,y\"\n")))
print(rows)
for r in csv.DictReader(io.StringIO("name,n\nx,1\ny,2\n")):
    print(r["name"], int(r["n"]))
