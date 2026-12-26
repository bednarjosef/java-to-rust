import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Objects that get their values one after the other, and never change once others have them. */
public class FilledBeforeGiven {
    static final class Row {
        String name;
        int count = 1;
        int delay;
        List<String> tags = new ArrayList<>();
        Row next;
    }

    static final class Unit {
        final Row row;
        int left;

        Unit(Row row) {
            this.row = row;
            this.left = row.count;
        }

        boolean step() {
            left--;
            return left > 0;
        }
    }

    private final Map<String, Row> rows = new HashMap<>();
    private final List<Unit> units = new ArrayList<>();
    private final List<Row> order = new ArrayList<>();

    Row read(String line, Row next) {
        Row row = new Row();
        String[] parts = line.split(",");
        row.name = parts[0];
        if (parts.length > 1) {
            row.count = Integer.parseInt(parts[1]);
        }
        if (parts.length > 2) {
            row.delay = row.count * Integer.parseInt(parts[2]);
        }
        if (row.count > 5) {
            return row;
        }
        row.next = next;
        return row;
    }

    void load(String[] lines) {
        Row last = null;
        for (String line : lines) {
            last = read(line, last);
            rows.put(last.name, last);
        }
        Row extra = new Row();
        extra.name = "extra";
        extra.delay = rows.size();
        extra.next = last;
        rows.put("extra", extra);
    }

    /** Goes to a list and a map at once, and is looked at after that. */
    int twice(String name, int count) {
        Row row = new Row();
        row.name = name;
        if (count > 0) {
            row.count = count;
        }
        order.add(row);
        rows.put(name, row);
        return row.count + order.size();
    }

    void spawn(String name, int times) {
        for (int i = 0; i < times; i++) {
            units.add(new Unit(rows.get(name)));
        }
    }

    int run() {
        int steps = 0;
        for (Unit unit : units) {
            while (unit.step()) {
                steps += 1 + unit.row.delay;
            }
        }
        return steps;
    }

    public static void main(String[] args) {
        FilledBeforeGiven all = new FilledBeforeGiven();
        all.load(new String[] {"knight", "archer,2,3", "goblin,3", "skeleton,15,1", "giant,1,9"});
        all.spawn("knight", 1);
        all.spawn("archer", 2);
        all.spawn("goblin", 2);
        all.spawn("extra", 1);
        all.spawn("skeleton", 1);
        System.out.println(all.run());
        for (String name : new String[] {"knight", "archer", "goblin", "skeleton", "giant", "extra"}) {
            Row row = all.rows.get(name);
            StringBuilder path = new StringBuilder(row.name);
            for (Row r = row.next; r != null; r = r.next) {
                path.append(" > ").append(r.name);
            }
            System.out.println(path + " " + row.count + " " + row.delay + " " + row.tags.size());
        }
        System.out.println(all.units.get(1).row == all.units.get(2).row);
        System.out.println(all.twice("witch", 4) + " " + all.twice("wall", 0));
        for (Row row : all.order) {
            System.out.println(row.name + " " + (all.rows.get(row.name) == row) + " " + row.count);
        }
    }
}
