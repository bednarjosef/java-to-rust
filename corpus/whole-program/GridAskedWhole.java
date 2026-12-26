import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.List;

/** Methods that are given most of what a grid, a traveller or a crane has, one thing after the other. */
public class GridAskedWhole {
    static final class Grid {
        final int width;
        final int height;
        final int[] heights;
        final boolean[] wet;
        final int bridge;
        int visits;

        Grid(int width, int height, int bridge) {
            this.width = width;
            this.height = height;
            this.bridge = bridge;
            this.heights = new int[width * height];
            this.wet = new boolean[width * height];
        }
    }

    static final class Traveller {
        final String name;
        int x;
        int y;
        int speed;
        boolean swims;
        int tired;

        Traveller(String name, int x, int y, int speed, boolean swims) {
            this.name = name;
            this.x = x;
            this.y = y;
            this.speed = speed;
            this.swims = swims;
        }
    }

    static final class Crane {
        final int reach;
        final int load;
        int angle = 30;
        int turns;

        Crane(int reach, int load) {
            this.reach = reach;
            this.load = load;
        }

        void swing(List<String> log, int by) {
            log.add(turned(reach, load, angle, turns, by));
            log.add(turned(reach, load, angle, turns, by + 1));
        }

        String turned(int reach, int load, int angle, int turns, int by) {
            this.turns++;
            this.angle += by;
            return "crane " + reach + "/" + load + " from " + angle + " to " + this.angle + " after " + turns;
        }
    }

    static int cost(int width, int height, int[] heights, boolean[] wet, int bridge, int x, int y, boolean swims) {
        if (x < 0 || y < 0 || x >= width || y >= height) {
            return -1;
        }
        int at = y * width + x;
        if (wet[at] && !swims && y != bridge) {
            return -1;
        }
        return 1 + heights[at] + (wet[at] ? 2 : 0);
    }

    static int reach(Grid grid, int fromX, int fromY, boolean swims) {
        int[] best = new int[grid.width * grid.height];
        ArrayDeque<int[]> open = new ArrayDeque<>();
        open.add(new int[] {fromX, fromY, 1});
        int found = 0;
        while (!open.isEmpty()) {
            int[] next = open.poll();
            int step = cost(grid.width, grid.height, grid.heights, grid.wet, grid.bridge, next[0], next[1], swims);
            grid.visits++;
            if (step < 0) {
                continue;
            }
            int at = next[1] * grid.width + next[0];
            int all = next[2] + step;
            if (best[at] != 0 && best[at] <= all) {
                continue;
            }
            if (best[at] == 0) {
                found++;
            }
            best[at] = all;
            open.add(new int[] {next[0] + 1, next[1], all});
            open.add(new int[] {next[0], next[1] + 1, all});
            open.add(new int[] {next[0] - 1, next[1], all});
        }
        return found;
    }

    /** What it goes by changes while it runs. */
    static int walk(Traveller who, int x, int y, int speed, boolean swims, int tired, Grid grid, int dx, int dy) {
        int gone = 0;
        while (gone < speed - tired) {
            int step = cost(grid.width, grid.height, grid.heights, grid.wet, grid.bridge, x + dx, y + dy, swims);
            if (step < 0) {
                break;
            }
            x += dx;
            y += dy;
            gone += step;
            who.x = x;
            who.y = y;
            who.tired++;
        }
        return gone;
    }

    static String seen(String name, int x, int y, int tired, String word) {
        return name + word + x + "," + y + (tired > 1 ? " (tired)" : "");
    }

    public static void main(String[] args) {
        Grid grid = new Grid(7, 5, 3);
        for (int i = 0; i < grid.heights.length; i++) {
            grid.heights[i] = i * 7 % 3;
            grid.wet[i] = i % grid.width == 3;
        }
        System.out.println(reach(grid, 0, 0, false) + " " + reach(grid, 0, 0, true) + " " + grid.visits);
        Grid small = new Grid(4, 6, 2);
        small.wet[6] = true;
        small.wet[10] = true;
        System.out.println(reach(small, 1, 1, false) + " " + small.visits);
        List<Traveller> all = new ArrayList<>();
        all.add(new Traveller("ann", 0, 0, 9, false));
        all.add(new Traveller("ben", 1, 3, 12, false));
        all.add(new Traveller("cid", 2, 1, 7, true));
        for (int turn = 0; turn < 2; turn++) {
            for (Traveller t : all) {
                int gone = walk(t, t.x, t.y, t.speed, t.swims, t.tired, grid, 1, 0);
                System.out.println(seen(t.name, t.x, t.y, t.tired, " is at ") + " after " + gone);
            }
        }
        Traveller last = all.get(all.size() - 1);
        System.out.println(seen(last.name, last.x, last.y, last.tired, " rests at "));
        List<String> log = new ArrayList<>();
        Crane crane = new Crane(4, 7);
        crane.swing(log, 5);
        crane.swing(log, 10);
        new Crane(9, 2).swing(log, 1);
        log.forEach(System.out::println);
        System.out.println(crane.turns + " " + crane.angle);
    }
}
