import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.stream.Collectors;
import java.util.stream.Stream;

/** Counts that cannot be below zero, where the failure for one that is would be caught. */
public class CountsInTries {
    static class Row {
        final List<String> cells = new ArrayList<>();

        Row with(String... all) {
            Collections.addAll(cells, all);
            return this;
        }

        int width() {
            return cells.size();
        }
    }

    static List<String> filled(Row row, Row header) {
        List<String> out = new ArrayList<>(row.cells);
        int missing = header.width() - row.width();
        if (missing < 0) {
            throw new IllegalArgumentException("too wide by " + -missing);
        }
        out.addAll(Collections.nCopies(missing, "-"));
        return out;
    }

    static String ruled(Row header) {
        List<String> lines = Stream.generate(() -> "=").limit(header.width()).collect(Collectors.toList());
        return String.join("+", lines) + "=".repeat(header.width());
    }

    static String shown(Row header, List<Row> rows) {
        StringBuilder out = new StringBuilder(ruled(header));
        for (Row row : rows) {
            try {
                List<String> cells = filled(row, header);
                out.append('|').append(String.join(" ", cells));
                out.append(cells.stream().skip(1).limit(2).collect(Collectors.joining("/")));
            } catch (IllegalArgumentException e) {
                out.append("|(").append(e.getMessage()).append(')');
            }
        }
        return out.toString();
    }

    public static void main(String[] args) {
        Row header = new Row().with("a", "b", "c");
        List<Row> rows = List.of(new Row().with("1"), new Row().with("1", "2", "3", "4", "5"), new Row().with("x", "y", "z"));
        try {
            System.out.println(shown(header, rows));
            System.out.println(shown(new Row(), rows));
        } catch (IllegalArgumentException e) {
            System.out.println("no: " + e.getMessage());
        }
    }
}
