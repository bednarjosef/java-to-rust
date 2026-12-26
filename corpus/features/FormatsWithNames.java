/** Formats that are kept under a name, or chosen from two. */
public class FormatsWithNames {
    private static final String STATE = "state [%s] of %s is %d%n";
    private static final int WIDTH = 8;
    private static final String WIDE = "%-" + WIDTH + "s|%n";

    private final String indent = "  ";
    private final String line = indent + "%-" + (28 - "    ".length()) + "s %s";

    static String state(String name, int n) {
        try {
            if (n < 0) {
                throw new IllegalStateException(String.format(STATE, name, "x", n));
            }
            return String.format(STATE, name, "y", n);
        } catch (IllegalStateException e) {
            return "caught " + e.getMessage();
        }
    }

    String line(String key, String value) {
        return String.format(line, key, value);
    }

    static void row(boolean wide, String x) {
        System.out.printf(wide ? "%10s|%n" : "%5s|%n", x);
        String text = String.format(wide ? "<%s>" : "(%s)", x);
        System.out.println(text);
    }

    static void all(int width, String... items) {
        String format = "%" + width + "s,";
        String plain = "%s;";
        for (String item : items) {
            System.out.printf(format, item);
            System.out.printf(plain, item);
        }
        System.out.println();
    }

    public static void main(String[] args) {
        System.out.print(state("a", 1) + state("b", -1));
        System.out.printf(WIDE, "u");
        System.out.println(new FormatsWithNames().line("key", "value"));
        row(true, "a");
        row(false, "b");
        all(4, "a", "b");
    }
}
