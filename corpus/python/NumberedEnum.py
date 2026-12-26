from enum import Enum, IntEnum, auto
class Level(IntEnum):
    LOW = 1
    HIGH = 3
class Color(Enum):
    RED = auto()
    BLUE = auto()
print(Level.LOW < Level.HIGH, Level.HIGH + 1, max(Level.LOW, Level.HIGH).name, Color.BLUE.value, Color.RED)
for c in Color:
    print(c.name, c.value)
