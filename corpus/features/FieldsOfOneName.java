/** A class has a field with the name of one that it has from above: an object has both. */
public class FieldsOfOneName {
    static abstract class Shape {
        final String name;
        int n;

        Shape(String name, int n) {
            this.name = name;
            this.n = n;
        }

        abstract int size();

        int twice() {
            n++;
            return n * 2;
        }
    }

    static class Square extends Shape {
        final String name;
        int n;

        Square(String name, int n) {
            super(name + "!", n + 1);
            this.name = name;
            this.n = n * n;
        }

        @Override
        int size() {
            n += 2;
            return n + super.n;
        }
    }

    static class Line extends Shape {
        Line(int n) {
            super("line", n);
        }

        @Override
        int size() {
            return n;
        }
    }

    public static void main(String[] args) {
        Shape[] all = {new Square("square", 3), new Line(4), new Square("other", args.length + 2)};
        for (Shape s : all) {
            System.out.println(s.name + " " + s.size() + " " + s.twice() + " " + s.size());
            if (s instanceof Square q) {
                System.out.println(q.name + " " + q.n + " " + ((Shape) q).n);
            }
        }
    }
}
