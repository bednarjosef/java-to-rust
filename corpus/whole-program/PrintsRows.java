import java.util.Arrays;
import java.util.concurrent.locks.ReentrantLock;

/** A printer with a lock, whose rows are objects that go back to it for everything. */
public class PrintsRows {
    static class Refused extends Exception {
        Refused(String message) {
            super(message);
        }
    }

    interface Action {
        void run(String what) throws Refused;
    }

    private final class Row {
        private boolean empty;
        private int seen;

        void accept(Object value) throws Refused {
            seen++;
            if (fresh) {
                empty = one(value, empty);
            } else {
                format(value, false);
            }
        }

        void finish() {
            end(empty, seen);
        }
    }

    private final StringBuilder out;
    private final ReentrantLock lock = new ReentrantLock();
    private boolean fresh = true;

    PrintsRows(StringBuilder out) {
        this.out = out;
    }

    private boolean one(Object value, boolean empty) throws Refused {
        boolean first = fresh;
        boolean later = format(value, first && !empty);
        if (first && !later) {
            fresh = false;
        }
        return later;
    }

    private boolean format(Object value, boolean first) throws Refused {
        String text = value == null ? "" : value.toString();
        if (text.startsWith("!")) {
            throw new Refused("refused " + text);
        }
        if (!first) {
            out.append(',');
        } else if (text.isEmpty()) {
            return true;
        }
        out.append(text);
        return false;
    }

    private void end(boolean empty, int seen) {
        if (empty) {
            out.append("\"\"");
        }
        out.append(" (").append(seen).append(")\n");
        fresh = true;
    }

    private static <E extends Exception> RuntimeException onwards(Exception e) throws E {
        @SuppressWarnings("unchecked")
        E same = (E) e;
        throw same;
    }

    void row(Iterable<?> values) throws Refused {
        lock.lock();
        try {
            Row row = new Row();
            values.forEach(value -> {
                try {
                    row.accept(value);
                } catch (Refused e) {
                    throw onwards(e);
                }
            });
            row.finish();
        } finally {
            lock.unlock();
        }
    }

    void row(Object... values) throws Refused {
        lock.lock();
        try {
            boolean empty = false;
            for (Object value : values) {
                empty = one(value, empty);
            }
            end(empty, values.length);
        } finally {
            lock.unlock();
        }
    }

    static void use(String what, Action action) throws Refused {
        try {
            action.run(what);
        } catch (Refused e) {
            System.out.println("not " + what);
            throw e;
        }
        System.out.println("used " + what);
    }

    public static void main(String[] args) {
        StringBuilder out = new StringBuilder();
        PrintsRows rows = new PrintsRows(out);
        try {
            use("nothing", what -> { });
            rows.row(Arrays.asList("a", "b c", "d"));
            rows.row("x", 1, 2.5, null, true);
            rows.row(Arrays.asList(""));
            rows.row(Arrays.asList("e", "!f", "g"));
        } catch (Refused e) {
            System.out.println(e.getMessage());
        }
        System.out.println(out);
    }
}
