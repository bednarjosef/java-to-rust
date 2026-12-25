// What a text is made of is worked out from left to right, also where a later part changes what an
// earlier one read, and a switch without a default goes past what it has no case for.
import java.util.*;

public class OrderInTexts {
    static class Pot {
        int n;

        int add(int k) {
            n += k;
            return n;
        }

        int same() {
            return n;
        }

        @Override
        public String toString() {
            return "pot " + n;
        }
    }

    static void one(int n) {
        switch (n) {
            case 3:
                System.out.println("three");
                break;
        }
    }

    static void lines(String s) {
        switch (s) {
            case "a" -> System.out.println("A");
            case "b" -> System.out.println("B");
        }
    }

    static void risky(int n) {
        switch (n) {
            case 1:
                if (n > 0) {
                    throw new IllegalStateException("one");
                }
                break;
            case 2:
                System.out.println("two");
        }
    }

    static int middle(int n) {
        switch (n) {
            default:
                return -1;
            case 1:
                return 10;
            case 2:
                n += 5;
            case 3:
                return n;
        }
    }

    enum Color {
        RED, GREEN, BLUE
    }

    static String mood(Color c) {
        String s = "";
        switch (c) {
            case RED:
                s += "hot";
            default:
                s += "-any";
            case BLUE:
                s += "-cold";
        }
        return s;
    }

    public static void main(String[] args) {
        int y = 3;
        System.out.println(y + " " + y++ + " " + y + " " + --y + " " + y);
        Pot p = new Pot();
        System.out.println(p + " " + p.add(2) + " " + p + " " + p.same());
        StringBuilder b = new StringBuilder("x");
        System.out.println(b + " " + b.append("y").length() + " " + b);
        String s = "s";
        System.out.println(s + (s += "t") + s);
        List<Integer> list = new ArrayList<>(List.of(1));
        System.out.println(list + " " + list.add(2) + " " + list + " " + list.size());
        String f = String.format("%d %d %d %s", y, y++, y, s) + String.format("%s|%d|%s", p, p.add(1), p);
        System.out.println(f);
        one(3);
        one(4);
        lines("b");
        lines("c");
        risky(2);
        risky(5);
        try {
            risky(1);
        } catch (IllegalStateException e) {
            System.out.println(e.getMessage());
        }
        System.out.println(middle(0) + " " + middle(1) + " " + middle(2) + " " + middle(3) + " " + middle(9));
        for (Color c : Color.values()) {
            System.out.print(mood(c) + " ");
        }
        System.out.println();
        Object lock = new Object();
        synchronized (lock) {
            System.out.println("held");
        }
        String none = args.length > 5 ? "a" : null;
        try {
            synchronized (none) {
                System.out.println("wrong");
            }
        } catch (NullPointerException e) {
            System.out.println("no lock");
            System.out.println(Needs.check("a") + Needs.check(none) + Needs.bare("abc") + Needs.bare(none));
        }
    }
}

class Needs {
    static String check(String s) {
        try {
            java.util.Objects.requireNonNull(s, "no text");
            return s;
        } catch (NullPointerException e) {
            return "npe " + e.getMessage();
        }
    }

    static int bare(String s) {
        try {
            return java.util.Objects.requireNonNull(s).length();
        } catch (NullPointerException e) {
            return -1;
        }
    }
}
