import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeSet;

/** Rows that are asked for their columns by name, and remember which ones they were asked for. */
public class WordsLent {
    static final class Row {
        final String name;
        final Map<String, String> cells = new HashMap<>();
        final TreeSet<String> asked = new TreeSet<>();

        Row(String name) {
            this.name = name;
        }

        Row with(String column, String value) {
            cells.put(column, value);
            return this;
        }

        String value(String column) {
            asked.add(column);
            return cells.get(column);
        }

        int number(String column) {
            String value = value(column);
            if (value == null) {
                return 0;
            }
            for (int i = 0; i < value.length(); i++) {
                if (!Character.isDigit(value.charAt(i))) {
                    throw new IllegalArgumentException(name + "." + column + " is not a number: " + value);
                }
            }
            return Integer.parseInt(value);
        }

        boolean flag(String column) {
            return "true".equals(value(column));
        }

        List<String> unread() {
            List<String> left = new ArrayList<>();
            for (String column : new TreeSet<>(cells.keySet())) {
                if (!asked.contains(column)) {
                    left.add(column);
                }
            }
            return left;
        }
    }

    static final class Log {
        final List<String> lines = new ArrayList<>();
        String last = "";

        void add(String line) {
            lines.add(line);
            last = line;
        }
    }

    public static void main(String[] args) {
        Log log = new Log();
        Row knight = new Row("knight").with("Speed", "60").with("Range", "12").with("Flies", "false").with("Color", "red");
        Row dragon = new Row("dragon").with("Speed", "9x").with("Flies", "true");
        for (Row row : List.of(knight, dragon)) {
            log.add("row");
            try {
                int sum = row.number("Speed") + row.number("Range") * 2 + row.number("Weight");
                log.add(row.name + " " + sum);
            } catch (IllegalArgumentException e) {
                log.add(e.getMessage());
            }
            if (row.flag("Flies")) {
                log.add("flies");
            }
            log.add("done");
            System.out.println(row.name + " asked " + row.asked + " unread " + row.unread());
        }
        for (String line : log.lines) {
            System.out.println(line);
        }
        System.out.println(log.last + " " + log.lines.size());
    }
}
