// `Object`s that hold unlike values (numbers, texts, flags, records, null): tested, taken apart,
// cast back, compared and printed.
public class ValuesOfManyKinds {
    record Point(int x, int y) {}

    static String classify(Object o) {
        return switch (o) {
            case null -> "nothing";
            case Integer i when i < 0 -> "negative int " + i;
            case Integer i -> "int " + i;
            case String s -> "text of length " + s.length();
            case Point(int x, int y) when x == y -> "diagonal point " + x;
            case Point p -> "point " + p;
            default -> "something else: " + o;
        };
    }

    static double number(Object o) {
        if (o instanceof Integer) {
            return (Integer) o;
        }
        if (o instanceof Double d) {
            return d;
        }
        if (o instanceof String s && !s.isEmpty()) {
            return s.length();
        }
        return -1;
    }

    static int count(Object[] in, Object wanted) {
        int n = 0;
        for (Object o : in) {
            if (wanted.equals(o)) {
                n++;
            }
        }
        return n;
    }

    public static void main(String[] args) {
        Object[] things = {null, -5, 12, "hello", new Point(7, 7), new Point(1, 2), 2.5, true, 12, ""};
        for (Object thing : things) {
            System.out.println(classify(thing) + " | " + number(thing) + " | " + thing);
        }
        System.out.println(count(things, 12) + " " + count(things, "hello") + " " + count(things, new Point(1, 2))
                + " " + count(things, "12") + " " + count(things, 12.0));
        String text = (String) things[3];
        int whole = (Integer) things[2];
        System.out.println(text.toUpperCase() + (whole + 1));
        things[2] = "now a text";
        System.out.println(classify(things[2]));
    }
}
