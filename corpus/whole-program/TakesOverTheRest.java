import java.util.List;

/** An object that takes over what a simpler one of its kind has, and adds what that cannot say. */
public class TakesOverTheRest {
    static final class Config {
        private final String key;
        private final int range;
        private final int sight;
        private final boolean ground;
        private final boolean air;
        private final List<Integer> steps;
        private final String name;
        private final int targets;
        private final boolean building;

        Config(String key, int range, int sight, boolean ground, boolean air) {
            this.key = key;
            this.range = range;
            this.sight = sight;
            this.ground = ground;
            this.air = air;
            this.steps = List.of(0);
            this.name = key;
            this.targets = 1;
            this.building = false;
        }

        Config(Config base, String name, int targets, boolean building, List<Integer> steps) {
            this.key = base.key;
            this.range = base.range;
            this.sight = base.sight;
            this.ground = base.ground;
            this.air = base.air;
            this.steps = steps;
            this.name = name;
            this.targets = targets;
            this.building = building;
        }

        int reach(int step) {
            return range + sight * steps.get(step % steps.size());
        }

        @Override
        public String toString() {
            return key + "/" + name + " " + range + "+" + sight + (ground ? " ground" : "") + (air ? " air" : "")
                + " x" + targets + (building ? " building " : " ") + steps;
        }
    }

    record Unit(String name, int range, int size, boolean flies) {}

    static Config config(Unit unit) {
        return new Config(
            new Config("unit", unit.range(), unit.range() * 2, !unit.flies(), unit.flies()),
            unit.name(),
            unit.size() + 1,
            unit.size() > 4,
            unit.size() > 2 ? List.of(1, 2, unit.size()) : List.of(3));
    }

    static final class Grid {
        private final int width;
        private final int height;
        private final int[] cells;
        private final int border;
        private final String title;
        private int marks;

        Grid(int width, int height, String title) {
            this.width = width;
            this.height = height;
            this.cells = new int[width * height];
            this.border = Math.max(width, height) / 2;
            this.title = title;
        }

        void mark(int x, int y) {
            if (x < width && y < height) {
                cells[y * width + x]++;
                marks++;
            }
        }

        String line() {
            int most = 0;
            for (int cell : cells) {
                most = Math.max(most, cell);
            }
            return title + " " + width + "x" + height + " border " + border + ": " + marks + ", at most " + most;
        }
    }

    public static void main(String[] args) {
        for (Unit unit : List.of(new Unit("Bat", 3, 1, true), new Unit("Golem", 1, 8, false))) {
            Config config = config(unit);
            System.out.println(config + " reaches " + config.reach(0) + " " + config.reach(2));
        }
        Grid grid = new Grid(6, 4, "Arena");
        for (int i = 0; i < 40; i++) {
            grid.mark(i % 7, i * i % 5);
        }
        System.out.println(grid.line());
    }
}
