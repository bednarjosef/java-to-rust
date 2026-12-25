import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Lists that are filled before an object gets them, and lists that still change afterwards. */
public class FilledThenGiven {
    interface Shape {
        int area();
    }

    record Tile(int width, int height) implements Shape {
        public int area() {
            return width * height;
        }
    }

    record Group(String name, List<Shape> parts) implements Shape {
        public int area() {
            int sum = 0;
            for (Shape part : parts) {
                sum += part.area();
            }
            return sum;
        }
    }

    /** Its lines change while the page has them. */
    record Page(String title, List<String> lines) {
        void add(String line) {
            lines.add(line);
        }
    }

    record Row(List<Integer> cells) {
    }

    static Group group(String name, int depth) {
        List<Shape> parts = new ArrayList<>();
        for (int i = 1; i <= 3; i++) {
            parts.add(depth == 0 ? new Tile(i, i + 1) : group(name + i, depth - 1));
        }
        return new Group(name, parts);
    }

    /** One list in all rows: each sees what is added later. */
    static List<Row> sharing() {
        List<Row> rows = new ArrayList<>();
        List<Integer> cells = new ArrayList<>();
        for (int i = 0; i < 3; i++) {
            cells.add(i * 10);
            rows.add(new Row(cells));
        }
        return rows;
    }

    static int early(int limit) {
        List<Long> squares = new ArrayList<>();
        for (long i = 0; ; i++) {
            squares.add(i * i);
            if (squares.size() > limit) {
                return total(squares);
            }
        }
    }

    static int total(List<Long> values) {
        long total = 0;
        for (long value : values) {
            total += value;
        }
        return (int) total;
    }

    public static void main(String[] args) {
        Group all = group("g", 2);
        Map<String, Group> byName = new HashMap<>();
        for (Shape part : all.parts()) {
            if (part instanceof Group inner) {
                byName.put(inner.name(), inner);
            }
        }
        System.out.println(all.area() + " " + byName.get("g2").area() + " " + byName.size());
        System.out.println(byName.get("g3").parts().size() + " " + all.parts().get(0).area());

        List<String> lines = new ArrayList<>();
        lines.add("one");
        Page page = new Page("notes", lines);
        Page same = new Page("copy", lines);
        page.add("two");
        lines.add("three");
        System.out.println(page.lines().size() + " " + same.lines() + " " + same.title());

        for (Row row : sharing()) {
            System.out.println(row.cells());
        }
        System.out.println(early(5));
    }
}
