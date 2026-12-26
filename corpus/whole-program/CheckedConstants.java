import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.function.ToIntFunction;

public class CheckedConstants {
    static class Check {
        static void that(boolean fine) {
            if (!fine) {
                throw new AssertionError("not fine");
            }
        }

        static void number(int n) {
            if (n < 0 || n > 255) {
                throw new IllegalArgumentException("no byte: " + n);
            }
        }
    }

    enum Target {
        CLASS(0x00), METHOD(0x01), LOCAL(0x40, true), BRANCH(0xff, true);

        private final int value;
        private final boolean local;

        Target(int value) {
            this(value, false);
        }

        Target(int value, boolean local) {
            if (value < 0 || value > 255) {
                throw new IllegalStateException("a byte is needed, not " + value);
            }
            this.value = value;
            this.local = local;
        }

        int value() {
            return value;
        }
    }

    enum Option {
        HELP("--help -h -?", "how to use it"), VERSION("--version", "the version"), OUT("-d  --out", null);

        final String[] names;
        final String first;
        final String text;

        Option(String names, String text) {
            this.names = names.trim().split("\\s+");
            Check.that(this.names.length >= 1);
            this.first = this.names[0];
            this.text = text;
        }

        boolean takes(String name) {
            for (String n : names) {
                if (n.equals(name)) {
                    return true;
                }
            }
            return false;
        }
    }

    enum Measure {
        LENGTH(String::length), BLANKS(Measure::blanks), DIGITS(s -> count(s, '0', '9'));

        final ToIntFunction<String> of;

        Measure(ToIntFunction<String> of) {
            this.of = of;
        }

        static int blanks(String s) {
            return count(s, ' ', ' ');
        }

        static int count(String s, char from, char to) {
            if (s.isEmpty()) {
                throw new IllegalArgumentException("nothing to count");
            }
            int n = 0;
            for (char c : s.toCharArray()) {
                if (c >= from && c <= to) {
                    n++;
                }
            }
            return n;
        }
    }

    static String tried(String name) {
        try {
            for (Option o : Option.values()) {
                if (o.takes(name)) {
                    return o + " " + o.first + " " + o.names.length + " " + o.text.length();
                }
            }
            Check.number(name.length() - 5);
            return "nothing takes " + name;
        } catch (Throwable t) {
            return t.getClass().getSimpleName();
        }
    }

    public static void main(String[] args) {
        for (String name : new String[] {"-h", "--version", "--out", "none", "nothing"}) {
            System.out.println(tried(name));
        }
        int sum = 0;
        List<String> locals = new ArrayList<>();
        for (Target t : Target.values()) {
            sum += t.value();
            if (t.local) {
                locals.add(t.name());
            }
        }
        System.out.println(sum + " " + Collections.unmodifiableList(locals));
        for (Measure m : Arrays.asList(Measure.values())) {
            System.out.println(m + " " + m.of.applyAsInt("a 1 b 22"));
        }
    }
}
