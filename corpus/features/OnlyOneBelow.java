public class OnlyOneBelow {
    interface Counted {
        int count();
    }

    abstract static class Store implements Counted {
        protected final StringBuilder log = new StringBuilder();
        private int kept;

        Store(String first) {
            log.append(first);
        }

        boolean keep(String what) {
            kept++;
            log.append(' ').append(what);
            return true;
        }

        void keepAll(String... all) {
            for (String one : all) {
                keep(one);
            }
        }

        abstract String name();

        String title() {
            return name() + " with " + kept;
        }

        @Override public int count() {
            return kept;
        }
    }

    static class Careful extends Store {
        private int refused;

        Careful() {
            super("begin");
        }

        @Override boolean keep(String what) {
            if (what.isEmpty()) {
                refused++;
                return false;
            }
            return super.keep(what.toLowerCase());
        }

        @Override String name() {
            return "careful";
        }

        @Override String title() {
            return super.title() + " and not " + refused;
        }
    }

    static class Few implements Counted {
        @Override public int count() {
            return 3;
        }
    }

    abstract static class Shape {
        static int made;
        final String color;

        Shape(String color) {
            this.color = color;
            made++;
        }

        abstract double area();

        boolean larger(Shape other) {
            return area() > other.area();
        }
    }

    abstract static class Straight extends Shape {
        final int sides;

        Straight(String color, int sides) {
            super(color);
            this.sides = sides;
        }
    }

    static class Box extends Straight {
        final double width;
        final double height;

        Box(String color, double width, double height) {
            super(color, 4);
            this.width = width;
            this.height = height;
        }

        @Override double area() {
            return width * height;
        }

        @Override public String toString() {
            return color + " " + sides + " " + area();
        }
    }

    static int total(Counted... all) {
        int n = 0;
        for (Counted c : all) {
            n += c.count();
        }
        return n;
    }

    public static void main(String[] args) {
        Store store = new Careful();
        store.keepAll("One", "", "TWO", "", "");
        System.out.println(store.keep("three") + " " + store.keep("") + " " + store.log);
        System.out.println(store.title() + ", " + store.count());
        System.out.println(total(store, new Few()));

        Shape small = new Box("red", 1.5, 2.5);
        Shape large = new Box("blue", 4.5, 3);
        System.out.println(small + ", " + large + ", " + large.larger(small) + small.larger(large) + " " + Shape.made);
    }
}
