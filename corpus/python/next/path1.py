from pathlib import Path
import os, tempfile
p = Path(tempfile.mkdtemp()) / "x.txt"
p.write_text("one\ntwo\n")
print(p.name, p.suffix, p.stem, p.exists(), p.read_text().splitlines())
with p.open() as f:
    print(sum(1 for _ in f))
p.unlink()
print(os.path.join("a", "b"), os.path.basename("/x/y.z"), os.path.splitext("y.z"))
