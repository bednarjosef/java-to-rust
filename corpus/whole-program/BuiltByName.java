import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** Steps that are built by the names of their rows, each once: a name that is not there would fail there. */
public class BuiltByName {
    static final class Row {
        final Map<String, String> fields = new LinkedHashMap<>();

        String text(String column) {
            return fields.get(column);
        }

        boolean has(String column) {
            return fields.containsKey(column);
        }
    }

    static final class Tables {
        final Map<String, Row> rows = new HashMap<>();

        Row row(String name) {
            Row row = rows.get(name);
            if (row == null) {
                throw new IllegalArgumentException("no row is called " + name);
            }
            return row;
        }
    }

    interface Step {
        String told();
    }

    record Say(String name, String words) implements Step {
        public String told() {
            return name + " says " + words;
        }
    }

    record Both(String name, List<Step> steps) implements Step {
        public String told() {
            StringBuilder out = new StringBuilder(name + ":");
            for (Step step : steps) {
                out.append(" ").append(step.told());
            }
            return out.toString();
        }
    }

    record Again(String name) implements Step {
        public String told() {
            return "again " + name;
        }
    }

    static final class Build {
        final Tables tables;
        final Map<String, Step> built = new HashMap<>();
        final Set<String> building = new HashSet<>();

        Build(Tables tables) {
            this.tables = tables;
        }

        Step step(String name) {
            Step done = built.get(name);
            if (done != null) {
                return done;
            }
            if (!building.add(name)) {
                return new Again(name);
            }
            Row row = tables.row(name);
            if (!row.has("Kind")) {
                throw new UnsupportedOperationException(name + " has no kind");
            }
            Step made = made(name, row);
            built.put(name, made);
            building.remove(name);
            return made;
        }

        private Step made(String name, Row row) {
            switch (row.text("Kind")) {
                case "Say":
                    if (row.has("Loud")) {
                        throw new UnsupportedOperationException(name + " is loud");
                    }
                    return new Say(name, row.text("Words"));
                case "Both":
                    List<Step> steps = new ArrayList<>();
                    for (String column : List.of("First", "Second", "Third")) {
                        if (row.has(column)) {
                            steps.add(step(row.text(column)));
                        }
                    }
                    return new Both(name, steps);
                default:
                    throw new UnsupportedOperationException(name + " is a " + row.text("Kind"));
            }
        }
    }

    static Step stepOf(Tables tables, String name) {
        return new Build(tables).step(name);
    }

    static Row row(String... pairs) {
        Row row = new Row();
        for (int i = 0; i < pairs.length; i += 2) {
            row.fields.put(pairs[i], pairs[i + 1]);
        }
        return row;
    }

    public static void main(String[] args) {
        Tables tables = new Tables();
        tables.rows.put("hello", row("Kind", "Say", "Words", "hello"));
        tables.rows.put("bye", row("Kind", "Say", "Words", "goodbye"));
        tables.rows.put("day", row("Kind", "Both", "First", "hello", "Second", "bye", "Third", "hello", "Next", "week"));
        tables.rows.put("week", row("Kind", "Both", "First", "day", "Second", "week"));
        tables.rows.put("shout", row("Kind", "Say", "Loud", "yes"));
        System.out.println(stepOf(tables, "day").told());
        System.out.println(stepOf(tables, tables.row("day").text("Next")).told());
        for (String name : new String[] {"shout"}) {
            try {
                System.out.println(stepOf(tables, name).told());
            } catch (UnsupportedOperationException e) {
                System.out.println("refused: " + e.getMessage());
            }
        }
    }
}
