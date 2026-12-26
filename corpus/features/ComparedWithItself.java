/** An object that is asked whether it equals itself, which looks like a mistake to a linter. */
public class ComparedWithItself {
    static final class Point {
        private final int x;
        private final String name;

        Point(int x, String name) {
            this.x = x;
            this.name = name;
        }

        @Override
        public boolean equals(Object other) {
            if (!(other instanceof Point)) {
                return false;
            }
            return x == ((Point) other).x && name.equals(((Point) other).name);
        }

        @Override
        public int hashCode() {
            return 31 * x + name.length();
        }

        String shown(String unnamed) {
            return name.isEmpty() ? unnamed : name + "@" + x;
        }
    }

    static Point moved(Point p, int by) {
        return new Point(p.x + by, p.name);
    }

    public static void main(String[] args) {
        Point a = new Point(3, "a");
        Point b = new Point(4, "");
        System.out.println(a.equals(a) + " " + a.equals(b) + " " + a.equals(moved(a, 0)));
        System.out.println(a.shown("none") + " " + b.shown("none") + " " + (b.hashCode() == b.hashCode()));
    }
}
