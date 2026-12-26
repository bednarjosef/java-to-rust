import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;

/** Numbers and texts that take tables and calls to find, but are the same in every run. */
public class FoundAtStart {
    record Entry(int id, String name, int arguments) {}

    enum Level {
        LOW(1), MIDDLE(5), HIGH(25);

        final int weight;

        Level(int weight) {
            this.weight = weight;
        }
    }

    static final class Functions {
        private static final List<Entry> ALL = List.of(
                new Entry(0, "tower_damaged", 0),
                new Entry(1, "Distance_To", 2),
                new Entry(2, "clamp", 3),
                new Entry(7, "random", 1));
        private static final Map<String, Entry> BY_NAME = new HashMap<>();

        static {
            for (Entry entry : ALL) {
                BY_NAME.put(entry.name().toLowerCase(Locale.ROOT), entry);
            }
        }

        static Entry byName(String name) {
            return BY_NAME.get(name.toLowerCase(Locale.ROOT));
        }

        static int id(String name) {
            Entry entry = byName(name);
            if (entry == null) {
                throw new IllegalArgumentException("no function " + name);
            }
            return entry.id();
        }
    }

    private static final int TOWER_DAMAGED = Functions.id("tower_damaged");
    private static final int DISTANCE = Functions.id("distance_to");
    private static final int RANDOM = Functions.id("RANDOM");
    private static final int WHOLE_WEIGHT = weights();
    private static final long PRODUCT = product(12);
    private static final String VERSION = version(3, 14);
    private static final int CHECK = check("tower_damaged");
    private static final int FIRST = next();
    private static final int SECOND = next();
    private static final int ARGUMENTS = Integer.parseInt(System.getProperty("arguments", "4"));
    private static int last = 100;

    private static int counter;

    private static int next() {
        return ++counter;
    }

    private static int weights() {
        int sum = 0;
        for (Level level : Level.values()) {
            sum += level.weight;
        }
        return sum;
    }

    private static long product(int n) {
        long all = 1;
        for (int i = 2; i <= n; i++) {
            all *= i;
        }
        return all;
    }

    private static String version(int major, int minor) {
        StringBuilder text = new StringBuilder("v");
        text.append(major).append('.').append(minor);
        return text.toString();
    }

    private static int check(String text) {
        int hash = 7;
        for (int i = 0; i < text.length(); i++) {
            hash = hash * 31 + text.charAt(i);
        }
        return hash;
    }

    static String call(int id, List<Integer> arguments) {
        if (id == TOWER_DAMAGED) {
            return "damaged";
        }
        if (id == DISTANCE) {
            return "distance " + (arguments.get(1) - arguments.get(0));
        }
        return id == RANDOM ? "random below " + arguments.get(0) : "unknown " + id;
    }

    public static void main(String[] args) {
        List<Integer> arguments = new ArrayList<>(List.of(3, 11, 40));
        for (String name : new String[] {"tower_damaged", "distance_to", "random", "clamp"}) {
            Entry entry = Functions.byName(name);
            System.out.println(entry.name() + "/" + entry.arguments() + " " + call(Functions.id(name), arguments));
        }
        last += WHOLE_WEIGHT;
        System.out.println(WHOLE_WEIGHT + " " + PRODUCT + " " + VERSION + " " + CHECK + " " + last);
        System.out.println(FIRST + " " + SECOND + " " + next() + " " + ARGUMENTS);
        try {
            Functions.id("nothing");
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
    }
}
