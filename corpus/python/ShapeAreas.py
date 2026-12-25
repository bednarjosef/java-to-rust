"""Shapes with a common base, and an enum of colours."""
import math
from abc import ABC, abstractmethod
from enum import Enum


class Color(Enum):
    RED = 1
    GREEN = 2
    BLUE = 3


class Shape(ABC):
    def __init__(self, name: str, color: Color) -> None:
        self.name = name
        self.color = color

    @abstractmethod
    def area(self) -> float: ...

    @abstractmethod
    def perimeter(self) -> float: ...

    def describe(self) -> str:
        return f"{self.color.name.lower()} {self.name}: {self.area():.2f} / {self.perimeter():.2f}"

    def __str__(self) -> str:
        return f"<{self.name}>"


class Circle(Shape):
    def __init__(self, radius: float, color: Color = Color.RED) -> None:
        super().__init__("circle", color)
        self.radius = radius

    def area(self) -> float:
        return math.pi * self.radius ** 2

    def perimeter(self) -> float:
        return 2 * math.pi * self.radius


class Rectangle(Shape):
    def __init__(self, width: float, height: float, color: Color) -> None:
        super().__init__("rectangle", color)
        self.width = width
        self.height = height

    def area(self) -> float:
        return self.width * self.height

    def perimeter(self) -> float:
        return 2 * (self.width + self.height)


class Square(Rectangle):
    def __init__(self, side: float) -> None:
        super().__init__(side, side, Color.BLUE)
        self.name = "square"

    def describe(self) -> str:
        return super().describe() + " (a square)"


def largest(shapes: list[Shape]) -> Shape:
    best = shapes[0]
    for s in shapes:
        if s.area() > best.area():
            best = s
    return best


def main() -> None:
    shapes: list[Shape] = [Circle(1.5), Rectangle(2.0, 3.5, Color.GREEN), Square(2.5), Circle(0.5, Color.GREEN)]
    for s in shapes:
        print(s.describe())
    print(largest(shapes))
    print(f"total {sum(s.area() for s in shapes):.3f}")
    by_color: dict[Color, int] = {}
    for s in shapes:
        by_color[s.color] = by_color.get(s.color, 0) + 1
    for color, n in by_color.items():
        print(color, color.name, color.value, n)
    print(Color.RED, [c.name for c in Color], Color(2), Color["BLUE"] is Color.BLUE)
    print(by_color)
    round_ones = [s for s in shapes if isinstance(s, Circle)]
    print(len(round_ones), [c.radius for c in round_ones])
    print(sorted(s.name for s in shapes))


if __name__ == "__main__":
    main()
