import java.util.*;
import java.util.function.Supplier;

/// Steps of recipes that are made by name when they are first needed, and that name one another, also in
/// a circle. Only a guest that has ordered nothing would ask for one without a name.
public class RecipesByName {
    static class BadRow extends RuntimeException {
        BadRow(String message) {
            super(message);
        }
    }

    record Row(String name, String kind, Map<String, String> fields) {}

    static class Tables {
        private final String version;
        private final Map<String, Row> rows = new HashMap<>();

        Tables(String version) {
            this.version = version;
        }

        void add(String name, String kind, String... fields) {
            Map<String, String> all = new HashMap<>();
            for (int i = 0; i < fields.length; i += 2) {
                all.put(fields[i], fields[i + 1]);
            }
            rows.put(name, new Row(name, kind, all));
        }

        Row row(String name) {
            Row row = rows.get(name);
            check(row != null, () -> "the tables of " + version + " have no step " + name);
            return row;
        }
    }

    static void check(boolean holds, Supplier<String> message) {
        if (!holds) {
            throw new IllegalStateException(message.get());
        }
    }

    interface Step {
        int minutes(int depth);

        String title();
    }

    record Wait(String title, int time) implements Step {
        public int minutes(int depth) {
            return time;
        }
    }

    record Both(String title, Step first, Step second) implements Step {
        public int minutes(int depth) {
            return depth == 0 ? 0 : first.minutes(depth - 1) + second.minutes(depth - 1);
        }
    }

    record Again(String title, Supplier<Step> step) implements Step {
        public int minutes(int depth) {
            return depth == 0 ? 0 : step.get().minutes(depth - 1);
        }
    }

    static class Maker {
        private final Tables tables;
        private final int scale;
        private final Map<String, Step> made = new HashMap<>();
        private final Set<String> making = new HashSet<>();

        Maker(Tables tables, int scale) {
            this.tables = tables;
            this.scale = scale;
        }

        Step step(String name) {
            try {
                return makeStep(name);
            } catch (BadRow e) {
                throw new UnsupportedOperationException(name + " " + e.getMessage(), e);
            }
        }

        private Step makeStep(String name) {
            Step done = made.get(name);
            if (done != null) {
                return done;
            }
            if (!making.add(name)) {
                return new Again(name, () -> made.get(name));
            }
            Row row = tables.row(name);
            Map<String, String> f = row.fields();
            Step step = switch (row.kind()) {
                case "wait" -> waiting(name, f);
                case "both" -> both(name, f);
                default -> throw new UnsupportedOperationException(name + " is a " + row.kind() + ", which nobody can cook");
            };
            making.remove(name);
            made.put(name, step);
            return step;
        }

        private Step waiting(String name, Map<String, String> f) {
            refuse(name, f, "heat");
            return new Wait(name, number(name, f, "time") * scale);
        }

        private Step both(String name, Map<String, String> f) {
            refuse(name, f, "time");
            String first = f.get("first");
            String second = f.get("second");
            if (first == null || second == null) {
                throw new BadRow("names one step where two are needed");
            }
            return new Both(name, step(first), step(second));
        }

        private int number(String name, Map<String, String> f, String field) {
            String text = f.get(field);
            if (text == null) {
                throw new BadRow("has no " + field);
            }
            for (char c : text.toCharArray()) {
                if (!Character.isDigit(c)) {
                    throw new UnsupportedOperationException(name + " says " + field + " " + text);
                }
            }
            return Integer.parseInt(text);
        }

        private void refuse(String name, Map<String, String> f, String field) {
            if (f.containsKey(field)) {
                throw new UnsupportedOperationException(name + " sets " + field + ", which is not for it");
            }
        }
    }

    static class Guest {
        final String name;
        private final List<String> orders;
        private final Map<String, Step> steps = new HashMap<>();
        private int turn;

        Guest(String name, List<String> orders) {
            this.name = name;
            this.orders = orders;
        }

        private String order() {
            return orders.isEmpty() ? null : orders.get(turn % orders.size());
        }

        int next(Tables tables) {
            Step step = steps.computeIfAbsent(order(), name -> new Maker(tables, turn + 1).step(name));
            turn++;
            System.out.println(name + " gets " + step.title());
            return step.minutes(3);
        }
    }

    public static void main(String[] args) {
        Tables tables = new Tables("spring");
        tables.add("rest", "wait", "time", "10");
        tables.add("boil", "wait", "time", "7");
        tables.add("soup", "both", "first", "boil", "second", "rest");
        tables.add("stew", "both", "first", "soup", "second", "stew");
        tables.add("raw", "none");
        tables.add("warm", "wait", "time", "5", "heat", "3");
        tables.add("half", "both", "first", "boil");
        tables.add("soon", "wait", "time", "1x");
        Guest anna = new Guest("Anna", List.of("soup", "stew"));
        Guest bert = new Guest("Bert", List.of("boil"));
        int all = 0;
        for (int i = 0; i < 4; i++) {
            all += anna.next(tables) + bert.next(tables);
        }
        System.out.println(all + " minutes");
        for (String name : List.of("raw", "warm", "half", "soon")) {
            try {
                System.out.println(new Guest("Carl", List.of(name)).next(tables));
            } catch (UnsupportedOperationException e) {
                System.out.println(e.getMessage());
            }
        }
    }
}
