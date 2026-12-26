"""Several files."""
from modules import shapes
import modules.shapes as sh
from modules.tools.text import title, LIMIT
from modules.tools import count
from statistics import mean, stdev


def area():
    return 5


def main():
    print(shapes.area(2, 3), area(), sh.UNIT)
    c = shapes.Circle(2)
    print(c, title("a b"), LIMIT, count.inc(), count.inc(), count.total)
    print(f"{mean([1, 2, 4]):.3f} {stdev([1.0, 2.5]):.3f}")


if __name__ == "__main__":
    main()
