/** Methods that are given a format and the values for it. */
public class FormatsPassedOn {
    static class Problem extends RuntimeException {
        final int line;

        Problem(int line, String format, Object... args) {
            super(String.format(format, args));
            this.line = line;
        }
    }

    static void log(String format, Object... args) {
        System.out.printf("[log] " + format + "%n", args);
    }

    static void say(String format, Object... args) {
        System.out.println(String.format(format, args));
    }

    static String quoted(String format, Object... args) {
        return "\"" + String.format(format, args) + "\"";
    }

    public static void main(String[] args) {
        log("start");
        log("%d of %s", 3, "four");
        say("%.2f%%", 12.345);
        System.out.println(quoted("%s-%s", 'a', true));
        try {
            throw new Problem(7, "line %,d is %s", 1234567, "wrong");
        } catch (Problem p) {
            System.out.println(p.line + ": " + p.getMessage());
        }
        try {
            throw new Problem(8, "no more");
        } catch (Problem p) {
            System.out.println(p.line + ": " + p.getMessage());
        }
    }
}
