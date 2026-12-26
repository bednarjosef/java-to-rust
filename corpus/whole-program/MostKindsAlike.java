import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Supplier;

/** Many kinds of a step share a row through a class of their own; one kind stands for another step. */
public class MostKindsAlike {
    record Row(String name, int delay, boolean repeats, String next) {}

    interface Step {
        String name();

        int delay();

        boolean repeats();

        Step next();

        int run(int value);
    }

    abstract static class RowStep implements Step {
        protected final Row row;
        private final Step next;

        RowStep(Row row, Step next) {
            this.row = row;
            this.next = next;
        }

        public String name() {
            return row.name();
        }

        public int delay() {
            return row.delay();
        }

        public boolean repeats() {
            return row.repeats();
        }

        public Step next() {
            return next;
        }
    }

    static final class Add extends RowStep {
        private final int amount;

        Add(Row row, Step next, int amount) {
            super(row, next);
            this.amount = amount;
        }

        public int run(int value) {
            return value + amount;
        }
    }

    static final class Twice extends RowStep {
        Twice(Row row, Step next) {
            super(row, next);
        }

        public int run(int value) {
            return value * 2;
        }
    }

    static final class Limit extends RowStep {
        private final int low;
        private final int high;

        Limit(Row row, Step next, int low, int high) {
            super(row, next);
            this.low = low;
            this.high = high;
        }

        public int run(int value) {
            return Math.max(low, Math.min(high, value));
        }
    }

    static final class Digits extends RowStep {
        Digits(Row row, Step next) {
            super(row, next);
        }

        public int run(int value) {
            int sum = 0;
            for (int left = Math.abs(value); left > 0; left /= 10) {
                sum += left % 10;
            }
            return sum;
        }
    }

    static final class Wait extends RowStep {
        Wait(Row row, Step next) {
            super(row, next);
        }

        public int run(int value) {
            return value + row.delay() / 100;
        }
    }

    static final class Label extends RowStep {
        private final String prefix;

        Label(Row row, Step next, String prefix) {
            super(row, next);
            this.prefix = prefix;
        }

        public int run(int value) {
            return value + prefix.length();
        }

        @Override
        public String name() {
            return prefix + row.name();
        }
    }

    /** Stands for a step that is made later. */
    static final class Later implements Step {
        private final String name;
        private final Supplier<Step> found;

        Later(String name, Supplier<Step> found) {
            this.name = name;
            this.found = found;
        }

        public String name() {
            return name;
        }

        public int delay() {
            return found.get().delay();
        }

        public boolean repeats() {
            return found.get().repeats();
        }

        public Step next() {
            return found.get().next();
        }

        public int run(int value) {
            return found.get().run(value);
        }
    }

    private final Map<String, Row> rows = new HashMap<>();
    private final Map<String, Step> made = new HashMap<>();
    private final List<String> open = new ArrayList<>();

    private Step step(String name) {
        if (name == null) {
            return null;
        }
        Step known = made.get(name);
        if (known != null) {
            return known;
        }
        if (open.contains(name)) {
            return new Later(name, () -> made.get(name));
        }
        open.add(name);
        Row row = rows.get(name);
        Step next = step(row.next());
        Step step = switch (name.charAt(0)) {
            case 'a' -> new Add(row, next, row.delay() / 10);
            case 't' -> new Twice(row, next);
            case 'l' -> new Limit(row, next, 5, 400);
            case 'd' -> new Digits(row, next);
            case 'w' -> new Wait(row, next);
            default -> new Label(row, next, "the ");
        };
        open.remove(name);
        made.put(name, step);
        return step;
    }

    private void row(String name, int delay, boolean repeats, String next) {
        rows.put(name, new Row(name, delay, repeats, next));
    }

    public static void main(String[] args) {
        MostKindsAlike steps = new MostKindsAlike();
        steps.row("add", 70, false, "twice");
        steps.row("twice", 20, true, "limit");
        steps.row("limit", 0, false, "digits");
        steps.row("digits", 30, false, "wait");
        steps.row("wait", 250, true, "end");
        steps.row("end", 10, false, "add");
        Step now = steps.step("add");
        int value = 3;
        int time = 0;
        for (int i = 0; i < 14 && now != null; i++) {
            value = now.run(value);
            time += now.delay();
            System.out.println(now.name() + ": " + value + " at " + time + (now.repeats() ? ", again" : ""));
            now = now.next();
        }
    }
}
