/** Kinds of one generic class behind `?`, and methods that say more of what they give than the interface. */
public class KindsLeftOpen {
    interface Maker<T> {
        T make();

        default String twice() {
            return make() + "" + make();
        }
    }

    record Box<T>(T held, int size) {
        Box<T> grown() {
            return new Box<>(held, size + 1);
        }
    }

    static class Words implements Maker<String> {
        private int made;

        @Override
        public String make() {
            made++;
            return "word" + made;
        }
    }

    static class Halves implements Maker<Double> {
        @Override
        public Double make() {
            return 0.5;
        }
    }

    interface Shape {
        Object size();
    }

    record Square(int side) implements Shape {
        @Override
        public Integer size() {
            return side * side;
        }
    }

    record Label(String text) implements Shape {
        @Override
        public String size() {
            return text.length() + " letters";
        }
    }

    static String shown(Object o) {
        if (o instanceof Box<?> b) {
            Box<?> more = b.grown();
            return "box of " + b.held() + " at " + more.size();
        }
        if (o instanceof Maker<?> m) {
            Object made = m.make();
            return "maker of " + made + " and " + m.twice();
        }
        if (o instanceof Shape s) {
            return "shape of " + s.size();
        }
        return "plain " + o;
    }

    public static void main(String[] args) {
        Maker<Character> letter = () -> 'x';
        Object[] all = {new Box<>("text", 1), new Box<>(12, 2), new Words(), new Halves(), letter,
            new Square(3), new Label("side"), "other", 7};
        for (Object o : all) {
            System.out.println(shown(o));
        }
        System.out.println(new Square(4).size() + 1);
        System.out.println(new Label("top").size().toUpperCase());
        System.out.println(new Box<>("ab", 0).grown().held().length());
    }
}
