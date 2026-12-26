import java.util.ArrayList;
import java.util.List;

/** Conditions that only constants decide, and what stands behind them. */
public class DecidedByConstants {
    static final boolean DEBUG = false;
    static final int HIDDEN_MS = 0;
    static final int EXTRA = HIDDEN_MS;
    static final int LEAST = 2;
    static final int MOST = 9;

    /** Only made where nothing ever is. */
    static class Trace {
        private final List<String> lines = new ArrayList<>();

        void add(String line) {
            lines.add(line);
        }

        String all() {
            return String.join("\n", lines);
        }
    }

    static int seen(int[] ages) {
        Trace trace = DEBUG ? new Trace() : null;
        int count = 0;
        for (int age : ages) {
            if (HIDDEN_MS > 0 && age < HIDDEN_MS) {
                continue;
            }
            if (DEBUG) {
                trace.add("saw " + age);
            }
            if (EXTRA != 0) {
                age += EXTRA;
            }
            if (LEAST < MOST) {
                count += Math.min(Math.max(age, LEAST), MOST);
            } else {
                count--;
            }
        }
        if (DEBUG && count > 0) {
            System.out.println(trace.all());
        }
        return !DEBUG || count > 3 ? count : -1;
    }

    public static void main(String[] args) {
        System.out.println(seen(new int[] {1, 5, 20}));
        System.out.println(seen(new int[] {}));
        System.out.println(DEBUG + " " + (LEAST < MOST) + " " + EXTRA);
    }
}
