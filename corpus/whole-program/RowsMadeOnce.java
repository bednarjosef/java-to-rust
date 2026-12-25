import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.function.IntUnaryOperator;

/** Rows that are made when they are first asked for, by what the rows belong to. */
public class RowsMadeOnce {
    private static final String[] BLUE = {"Knight", "Archer", "Giant"};
    private static final String[] RED = {"Bomber", "Archer", "Wizard"};

    record Row(String name, int amount) {}

    static final class Source {
        final int factor;
        int made;

        Source(int factor) {
            this.factor = factor;
        }

        Row build(String name, Unit of) {
            if (name.isEmpty()) {
                throw new IllegalArgumentException("a row without a name for " + of.name);
            }
            made++;
            of.asked++;
            return new Row(name, name.length() * factor + of.asked);
        }
    }

    static final class Unit {
        final String name;
        final String title;
        final Field field;
        private final Map<String, Row> rows = new HashMap<>();
        private final Map<String, Integer> numbers = new HashMap<>();
        private final List<String> calls = new ArrayList<>();
        int asked;
        Unit other;

        Unit(String name, String title, Field field) {
            this.name = name;
            this.title = title;
            this.field = field;
        }

        String shown() {
            return title == null ? name : title + " " + name;
        }

        int amount(String key) {
            Row row = rows.computeIfAbsent(key, k -> field.source.build(k, this));
            return row.amount();
        }

        int number(String key) {
            return numbers.computeIfAbsent(key, k -> field.source.build(k, this).amount() * 2);
        }

        void step() {
            List<String> done = calls;
            done.clear();
            field.moved(this);
            if (asked > 2) {
                done.add("asked");
            }
            if (other != null && Objects.equals(other.shown(), shown())) {
                done.add("twin");
            }
            done.add("stepped " + field.moves);
        }
    }

    static final class Field {
        final Source source = new Source(3);
        final List<Unit> units = new ArrayList<>();
        final String[] blue;
        final String[] red;
        int moves;

        Field(String[] blue, String[] red) {
            this.blue = blue;
            this.red = red;
        }

        void moved(Unit unit) {
            moves += unit.asked;
            unit.asked++;
        }

        int all(int from, IntUnaryOperator more) {
            int sum = from;
            for (Unit u : units) {
                sum += more == null ? u.asked : more.applyAsInt(u.asked);
            }
            return sum;
        }
    }

    static int pick(int[] numbers, String text) {
        try {
            return numbers[text.length()] / text.indexOf('e');
        } catch (ArrayIndexOutOfBoundsException e) {
            return -1;
        } catch (NullPointerException e) {
            return -2;
        } catch (ArithmeticException e) {
            return -3;
        }
    }

    public static void main(String[] args) {
        Field field = new Field(BLUE, RED);
        for (String name : field.blue) {
            field.units.add(new Unit(name, null, field));
        }
        for (String name : field.red) {
            field.units.add(new Unit(name, name.equals("Wizard") ? "Old" : null, field));
        }
        for (int i = 0; i < field.units.size(); i++) {
            field.units.get(i).other = field.units.get(field.units.size() - 1 - i);
        }
        for (int round = 0; round < 3; round++) {
            for (Unit unit : field.units) {
                int got = unit.amount("speed") + unit.amount(unit.name) + unit.number("life" + round);
                unit.step();
                System.out.println(unit.shown() + " " + got + " " + unit.calls);
            }
        }
        System.out.println(field.source.made + " made, " + field.moves + " moves");
        int extra = args.length + 4;
        for (int round = 0; round < 2; round++) {
            System.out.println(field.all(round, round == 1 ? n -> n * extra : null));
        }
        try {
            field.units.get(1).amount("");
        } catch (IllegalArgumentException e) {
            System.out.println("no: " + e.getMessage());
        }
        int[] numbers = {7, 8, 9, 10, 11, 12};
        String[] texts = {"tree", "eel", "a longer text", null, "one"};
        for (String text : texts) {
            System.out.println(pick(numbers, text));
        }
    }
}
