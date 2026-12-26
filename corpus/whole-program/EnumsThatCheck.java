import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Codes that test their number as they are made, with a helper whose name others have too. */
public class EnumsThatCheck {
    static class Check {
        static void that(boolean holds, String text) {
            if (!holds) {
                fail(text);
            }
        }

        static void fail(String text) {
            throw new IllegalStateException(text);
        }
    }

    static class Log {
        int lines;

        void that(boolean holds, String text) {
            lines++;
            System.out.println(lines + " " + holds + " " + text);
        }

        void fail(String text) {
            that(false, text);
        }
    }

    enum Code {
        OPEN(1, "open", "o"),
        CLOSED(2, "closed"),
        LOCKED(200, "locked", "l", "bolted");

        static final Map<String, Code> BY_NAME = new HashMap<>();

        static {
            for (Code c : values()) {
                for (String name : c.names) {
                    BY_NAME.put(name, c);
                }
            }
        }

        final int number;
        final List<String> names;

        Code(int number, String name, String... others) {
            Check.that(number > 0 && number < 256, "a byte: " + number);
            if (name.isEmpty()) {
                Check.fail("no name");
            }
            this.number = number;
            List<String> all = new ArrayList<>(1 + others.length);
            all.add(name);
            Collections.addAll(all, others);
            this.names = Collections.unmodifiableList(all);
        }

        boolean isWide() {
            return number > 127;
        }
    }

    public static void main(String[] args) {
        Log log = new Log();
        for (Code c : Code.values()) {
            log.that(c.isWide(), c + " " + c.number + " " + c.names);
        }
        log.fail("bolted is " + Code.BY_NAME.get("bolted") + ", x is " + Code.BY_NAME.get("x"));
        try {
            Check.that(Code.LOCKED.names.size() > 3, "few names");
        } catch (IllegalStateException e) {
            log.fail(e.getMessage());
        }
    }
}
