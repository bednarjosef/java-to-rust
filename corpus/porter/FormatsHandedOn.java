/** Formats that go through constructors and methods with their values, and those that tests choose. */
public class FormatsHandedOn {
    static final class Reader {
        private final String text;
        private int at;

        Reader(String text) {
            this.text = text;
        }

        int place() {
            return at;
        }

        String lineAndColumn() {
            int line = 1;
            int column = 1;
            for (int i = 0; i < at; i++) {
                if (text.charAt(i) == '\n') {
                    line++;
                    column = 1;
                } else {
                    column++;
                }
            }
            return line + ":" + column;
        }

        char next() {
            return text.charAt(at++);
        }

        boolean more() {
            return at < text.length();
        }
    }

    static final class Problem {
        private final int place;
        private final String where;
        private final String message;

        Problem(Reader reader, String message) {
            this.place = reader.place();
            this.where = reader.lineAndColumn();
            this.message = message;
        }

        Problem(Reader reader, String format, Object... values) {
            place = reader.place();
            where = reader.lineAndColumn();
            this.message = String.format(format, values);
        }

        @Override
        public String toString() {
            return "<" + where + "> (" + place + "): " + message;
        }
    }

    static final class Step {
        private final int step;
        private final int offset;

        Step(int step, int offset) {
            this.step = step;
            this.offset = offset;
        }

        @Override
        public String toString() {
            String format =
                (step == 0) ? ":%s(%3$d)"
                : (offset == 0) ? ":%s(%2$dn)"
                : ":%s(%2$dn%3$+d)";
            return String.format(format, "nth", step, offset);
        }
    }

    private Problem last;
    private int problems;

    private void problem(Reader reader, String format, Object... values) {
        problems++;
        last = new Problem(reader, format, values);
    }

    private void check(Reader reader) {
        while (reader.more()) {
            char c = reader.next();
            if (Character.isUpperCase(c)) {
                problem(reader, "Unexpected character '%s' after %d", c, reader.place());
            } else if (c == '!') {
                problem(reader, "Unexpected end [%s]", reader.text.toUpperCase());
            }
        }
    }

    public static void main(String[] args) {
        FormatsHandedOn all = new FormatsHandedOn();
        all.check(new Reader("one\ntWo"));
        System.out.println(all.last);
        all.check(new Reader("a\nb!"));
        System.out.println(all.last + " " + all.problems);
        System.out.println(new Problem(new Reader(""), "nothing"));
        System.out.println(new Step(0, 3) + " " + new Step(2, 0) + " " + new Step(2, 1) + " " + new Step(-1, -4));
        boolean wide = all.problems > 1;
        System.out.printf(wide ? "%5d|%n" : all.problems == 0 ? "%d|%n" : "%-5d|%n", all.problems);
    }
}
