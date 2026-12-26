"""Shapes."""
from dataclasses import dataclass
import math

UNIT = "cm"


def area(w: "int", h):
    return w * h


@dataclass
class Circle:
    r: float

    def size(self) -> "float":
        return math.pi * self.r ** 2


if __name__ == "__main__":
    print("not here")
