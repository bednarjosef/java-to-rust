public class FieldsTested {
    static abstract class Shape {
        abstract int area();
    }

    static class Square extends Shape {
        final int side;

        Square(int side) {
            this.side = side;
        }

        int area() {
            return side * side;
        }
    }

    static class Bar extends Shape {
        final int width;
        final int height;

        Bar(int width, int height) {
            this.width = width;
            this.height = height;
        }

        int area() {
            return width * height;
        }
    }

    static class Holder {
        Shape shape;
        final Shape first;
        Holder next;

        Holder(Shape shape, Holder next) {
            this.shape = shape;
            this.first = shape;
            this.next = next;
        }

        int side() {
            if (shape instanceof Square) {
                return ((Square) shape).side;
            }
            return -1;
        }

        int turned() {
            if (shape instanceof Bar && ((Bar) shape).width > 1) {
                int before = ((Bar) shape).width;
                shape = new Bar(((Bar) shape).height, before);
                return ((Bar) shape).width;
            }
            return 0;
        }

        boolean flatten() {
            shape = new Bar(shape.area(), 1);
            return true;
        }

        int flattened() {
            if (shape instanceof Square && flatten()) {
                return ((Bar) shape).width;
            }
            return shape instanceof Bar ? ((Bar) shape).height : 0;
        }

        int far() {
            if (next != null && next.shape instanceof Square) {
                int side = ((Square) next.shape).side;
                next.flatten();
                return side * 100 + ((Bar) next.shape).width;
            }
            return next == null ? -1 : next.shape.area();
        }
    }

    static String sides(Holder h) {
        String out = "";
        while (h.shape instanceof Square) {
            out += ((Square) h.shape).side + " ";
            if (h.next == null) {
                break;
            }
            h = h.next;
        }
        return out + (h.first instanceof Square ? ((Square) h.first).side : h.first.area());
    }

    public static void main(String[] args) {
        Holder last = new Holder(new Bar(2, 5), null);
        Holder middle = new Holder(new Square(4), last);
        Holder first = new Holder(new Square(3), middle);
        System.out.println(sides(first) + " " + first.side() + " " + last.side());
        System.out.println(last.turned() + " " + middle.turned() + " " + last.turned());
        System.out.println(first.far() + " " + middle.far() + " " + last.far());
        System.out.println(first.flattened() + " " + middle.flattened() + " " + last.flattened());
        System.out.println(sides(first) + "; " + sides(middle));
        first.shape = new Square(1);
        middle.shape = first.shape;
        try {
            if (middle.shape instanceof Square) {
                middle.shape = last.shape;
                System.out.println(((Square) middle.shape).side);
            }
        } catch (ClassCastException e) {
            System.out.println("a bar");
        }
    }
}
