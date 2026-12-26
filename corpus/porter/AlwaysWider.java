public class AlwaysWider {
    static final int SCALE = 1000;
    static final int STEP = 3;

    record Point(int x, int y) {}

    static int dot(Point a, Point b) {
        return a.x() * b.x() + a.y() * b.y();
    }

    /** The products do not fit in 32 bits, and their quotients do. */
    static Point nearest(Point from, Point to, Point p) {
        int dx = to.x() - from.x();
        int dy = to.y() - from.y();
        long length = (long) dx * dx + (long) dy * dy;
        if (length == 0) {
            return from;
        }
        int part = dot(new Point(dx, dy), new Point(p.x() - from.x(), p.y() - from.y()));
        long s = (long) part * SCALE / length;
        if (s < 0) {
            s = 0;
        } else if (s > SCALE) {
            s = SCALE;
        }
        return new Point((int) (s * dx / SCALE) + from.x(), (int) (s * dy / SCALE) + from.y());
    }

    /** What is only a number of 32 bits by a cast stays cut off. */
    static long twice(long n) {
        int low = (int) n;
        return (long) low * low + (long) low;
    }

    static double middle(int a, int b) {
        int sum = a + b;
        double half = (double) sum / 2;
        return half * half - (double) sum;
    }

    /** It changes, so that it wraps where it did. */
    static long rounds(int start) {
        int n = start;
        long sum = 0;
        for (int i = 0; i < 3; i++) {
            sum += (long) n * 10;
            n += STEP;
            sum -= (long) n;
        }
        return sum;
    }

    static String shown(int n) {
        int near = n / STEP;
        long square = (long) near * near;
        return near + "^2 = " + square + ", " + (long) near;
    }

    public static void main(String[] args) {
        Point zero = new Point(0, 0);
        Point far = new Point(30000, 20000);
        for (Point p : new Point[] {zero, far, new Point(-5, 7), new Point(20000, 1), new Point(1, 32000)}) {
            System.out.println(nearest(zero, far, p) + " " + nearest(far, zero, p) + " " + nearest(p, p, far));
        }
        for (long n : new long[] {0, -1, 1L << 31, (1L << 32) + 5, Long.MAX_VALUE}) {
            System.out.println(twice(n));
        }
        System.out.println(middle(0, 0) + " " + middle(-3, 2) + " " + middle(Integer.MAX_VALUE, 0));
        System.out.println(rounds(0) + " " + rounds(-1) + " " + rounds(Integer.MAX_VALUE - 9));
        System.out.println(shown(0) + "; " + shown(-7) + "; " + shown(Integer.MAX_VALUE) + "; " + shown(Integer.MIN_VALUE));
    }
}
