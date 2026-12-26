import java.util.ArrayList;
import java.util.List;

/** A name that objects only get later, in a list with others, next to lists whose texts can be missing. */
public class NamesGivenLater {
    static final class View {
        private String name;
        private final int side;

        View(int side) {
            this.side = side;
        }

        void setName(String name) {
            this.name = name;
        }

        String getName() {
            return name;
        }
    }

    static final class Unit {
        final View view;
        private String buff;

        Unit(int side) {
            view = new View(side);
        }

        void named(String name) {
            view.setName(name);
        }
    }

    private final List<Unit> units = new ArrayList<>();
    private final List<String> buffs = new ArrayList<>();

    Unit add(int side) {
        Unit unit = new Unit(side);
        units.add(unit);
        buffs.add(side == 0 ? null : "rage");
        return unit;
    }

    List<String> names() {
        List<String> names = new ArrayList<>();
        for (Unit unit : units) {
            names.add(unit.view.getName());
        }
        return names;
    }

    int plain() {
        int count = 0;
        for (String buff : buffs) {
            if (buff == null) {
                count++;
            }
        }
        return count;
    }

    String shown() {
        String[] rows = new String[units.size()];
        for (int i = 0; i < units.size(); i++) {
            if (i != 1) {
                rows[i] = units.get(i).view.getName() + "/" + units.get(i).view.side;
            }
        }
        StringBuilder out = new StringBuilder();
        for (String row : rows) {
            out.append(row == null ? "-" : row).append(' ');
        }
        return out.toString().trim();
    }

    public static void main(String[] args) {
        NamesGivenLater world = new NamesGivenLater();
        String[] names = {"knight", "archer", "giant"};
        for (int i = 0; i < names.length; i++) {
            Unit unit = world.add(i % 2);
            unit.named(names[i] + "_" + i);
        }
        System.out.println(world.names());
        System.out.println(world.plain());
        System.out.println(world.shown());
        for (Unit unit : world.units) {
            System.out.println(unit.view.getName() + " " + unit.view.getName().length()
                    + (unit.view.getName().startsWith("a") ? " a" : ""));
        }
    }
}
