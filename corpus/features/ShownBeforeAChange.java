// A text is put together from left to right: what comes before a call shows what was there before the
// call changed it, what comes after shows the change.
public class ShownBeforeAChange {
    static class Counter {
        static int made;
        int n;
        String name = "n0";
        final StringBuilder log = new StringBuilder("a");

        int bump() {
            n++;
            return n;
        }

        String note() {
            log.append("x");
            return "done";
        }

        String rename() {
            name = name + "!";
            return name;
        }

        static int make() {
            return ++made;
        }

        void show() {
            System.out.println(n + " " + bump() + " " + n);
            System.out.println(log.toString() + " " + note() + " " + log);
            System.out.println(log + " " + note());
            System.out.println(name + " " + rename() + " " + name);
            System.out.println(made + " " + make() + " " + made);
            String both = name + rename();
            int sum = n + bump() * n;
            System.out.println(both + " " + sum);
            use(n, bump());
            use(n, n = 7);
        }

        void use(int a, int b) {
            System.out.println(a + "," + b);
        }
    }

    static int grow(int[] a) {
        a[0]++;
        return a[0];
    }

    static String join(String a, String b) {
        return a + "|" + b;
    }

    public static void main(String[] args) {
        Counter c = new Counter();
        c.show();
        System.out.println(c.n + " " + c.bump() + " " + c.n);
        System.out.println(join(c.name, c.rename()) + " " + c.name);
        int[] a = {1, 2};
        System.out.println(a[0] + " " + grow(a) + " " + a[0]);
        int x = 3;
        System.out.println(x + " " + (x = 5) + " " + x++ + " " + x);
        int sum = a[0] + grow(a) * a[0];
        System.out.println(sum + " " + Math.max(a[0], grow(a)) + " " + (a[0] == grow(a)) + " " + (a[0] < grow(a)));
        System.out.println(c.n + (c.n += 2) + c.n);
    }
}
