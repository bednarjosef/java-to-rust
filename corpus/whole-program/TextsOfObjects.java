import java.util.ArrayList;
import java.util.List;

/** Objects whose text is asked for by name, and shown. */
public class TextsOfObjects {
    static class Window {
        private final double[] values;
        private int filled;

        Window(int size) {
            values = new double[size];
        }

        void add(double v) {
            values[filled % values.length] = v;
            filled++;
        }

        @Override
        public String toString() {
            StringBuilder text = new StringBuilder("Window[");
            for (int i = 0; i < Math.min(filled, values.length); i++) {
                if (i > 0) {
                    text.append(", ");
                }
                text.append(values[i]);
            }
            return text.append("]").toString();
        }
    }

    static class Name {
        private final String first;
        private final String last;

        Name(String first, String last) {
            this.first = first;
            this.last = last;
        }

        @Override
        public String toString() {
            if (last == null) {
                return first;
            }
            return last + ", " + first;
        }
    }

    static class Shape {
        @Override
        public String toString() {
            return "shape";
        }
    }

    static class Square extends Shape {
        private final int side;

        Square(int side) {
            this.side = side;
        }

        @Override
        public String toString() {
            return side + "x" + side + " " + super.toString();
        }
    }

    static class Code {
        private String text = "none";

        @Override
        public String toString() {
            return text;
        }
    }

    public static void main(String[] args) {
        Window window = new Window(3);
        window.add(1.5);
        String before = window.toString();
        for (int i = 0; i < 4; i++) {
            window.add(i);
        }
        System.out.println(before + " " + window.toString().length() + " " + window);

        List<Name> names = new ArrayList<>();
        names.add(new Name("Ada", "Lovelace"));
        names.add(new Name("Plato", null));
        for (Name name : names) {
            String text = name.toString();
            System.out.println(text.toUpperCase() + " " + text.equals(name.toString()));
        }

        Shape[] shapes = {new Shape(), new Square(4)};
        int length = 0;
        for (Shape shape : shapes) {
            length += shape.toString().length();
        }
        System.out.println(length + " " + shapes[1]);

        Code code = new Code();
        String none = code.toString();
        code.text = "E" + none.length();
        System.out.println(none + " " + code.toString());
    }
}
