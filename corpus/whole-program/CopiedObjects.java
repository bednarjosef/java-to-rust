import java.util.*;

// `clone()` of the program's own classes: every field is copied, what they refer to is shared
// until the class copies it too, and a subclass is copied as what it is.
public class CopiedObjects {
    static class Board implements Cloneable {
        int[] cells = new int[4];
        int moves;
        final String name;
        List<String> log = new ArrayList<>();

        Board(String name) {
            this.name = name;
        }

        void play(int at, int by) {
            cells[at] = by;
            moves++;
            log.add(name + at);
        }

        @Override
        public Board clone() {
            try {
                Board b = (Board) super.clone();
                b.cells = cells.clone();
                return b;
            } catch (CloneNotSupportedException e) {
                throw new AssertionError(e);
            }
        }

        @Override
        public String toString() {
            return name + Arrays.toString(cells) + moves + log;
        }
    }

    static abstract class Shape implements Cloneable {
        int x;

        Shape at(int x) {
            Shape s;
            try {
                s = (Shape) clone();
            } catch (CloneNotSupportedException e) {
                return null;
            }
            s.x = x;
            return s;
        }

        abstract int area();
    }

    static class Square extends Shape {
        int side;

        Square(int side) {
            this.side = side;
        }

        int area() {
            return side * side + x;
        }
    }

    static class Bar extends Shape {
        int length = 7;

        int area() {
            return length + x;
        }
    }

    enum Level {
        LOW, HIGH
    }

    public static void main(String[] args) {
        Board a = new Board("a");
        a.play(1, 5);
        Board b = a.clone();
        b.play(2, 6);
        a.play(0, 9);
        System.out.println(a);
        System.out.println(b);
        Shape s = new Square(3);
        Shape t = s.at(10);
        System.out.println(s.area() + " " + t.area() + " " + new Bar().at(1).area() + " " + (t instanceof Square));
        int[] parent = new int[5];
        Arrays.setAll(parent, i -> i * i);
        String[] names = new String[3];
        Arrays.setAll(names, i -> "n" + i);
        System.out.println(Arrays.toString(parent) + Arrays.toString(names));
        System.out.println(Enum.valueOf(Level.class, "HIGH").ordinal());
    }
}
