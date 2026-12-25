import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.TreeMap;

/** Lists that methods fill for the one that made them, and that records then hold. */
public class FilledByOthers {
    record Unit(String name, int speed, Skill skill, List<String> unknown) {
        Unit {
            unknown = List.copyOf(unknown);
        }

        Unit slower() {
            return new Unit(name, speed / 2, skill, unknown);
        }
    }

    record Skill(String name, List<String> unknown) {
        Skill {
            unknown = unknown == null ? List.of() : List.copyOf(unknown);
        }
    }

    private static int number(Map<String, String> row, String column, List<String> unknown) {
        String text = row.get(column);
        if (text == null) {
            return 0;
        }
        if (text.isEmpty() || !Character.isDigit(text.charAt(0))) {
            unknown.add(column + "=" + text);
            return 0;
        }
        return Integer.parseInt(text);
    }

    private static void rest(Map<String, String> row, List<String> known, List<String> unknown) {
        for (String column : row.keySet()) {
            if (!known.contains(column)) {
                unknown.add(column);
            }
        }
        warn(unknown);
    }

    private static void warn(List<String> unknown) {
        if (unknown.size() > 1) {
            unknown.add("and " + unknown.size() + " in all");
        }
    }

    private static List<String> with(List<String> some, String more) {
        List<String> all = new ArrayList<>(some);
        all.add(more);
        return all;
    }

    static Unit unit(Map<String, String> row) {
        List<String> unknown = new ArrayList<>();
        int speed = number(row, "speed", unknown);
        Unit unit = new Unit(row.get("name"), speed, skill(row), unknown);
        rest(row, List.of("name", "speed", "skill", "skill.power"), unknown);
        if (speed > 100) {
            unknown.add("too fast");
        }
        if (!unknown.equals(unit.unknown())) {
            unit = new Unit(unit.name(), unit.speed(), unit.skill(), unknown);
        }
        return unit;
    }

    static Skill skill(Map<String, String> row) {
        String name = row.get("skill");
        if (name == null) {
            return null;
        }
        List<String> unknown = new ArrayList<>();
        int power = number(row, "skill.power", unknown);
        Skill skill = new Skill(name, unknown);
        return power > 9 ? new Skill(name + "!", with(skill.unknown(), "power " + power)) : skill;
    }

    private static Map<String, String> row(String... cells) {
        Map<String, String> row = new TreeMap<>();
        for (int i = 0; i < cells.length; i += 2) {
            row.put(cells[i], cells[i + 1]);
        }
        return row;
    }

    public static void main(String[] args) {
        List<Unit> units = new ArrayList<>();
        units.add(unit(row("name", "knight", "speed", "60")));
        units.add(unit(row("name", "archer", "speed", "fast", "arrows", "3", "range", "5")));
        units.add(unit(row("name", "witch", "speed", "120", "skill", "raise", "skill.power", "many")));
        units.add(unit(row("name", "golem", "speed", "30", "skill", "smash", "skill.power", "12")));
        units.add(units.get(2).slower());
        for (Unit unit : units) {
            System.out.println(unit);
        }
        Unit witch = units.get(2);
        for (Unit unit : units) {
            boolean same = Objects.equals(unit.skill(), witch.skill());
            System.out.println(unit.name() + " " + same + " " + unit.equals(witch.slower()));
        }
    }
}
