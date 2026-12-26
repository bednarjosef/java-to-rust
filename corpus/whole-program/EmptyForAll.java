import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/** Buckets that all begin with the same empty array, and records with the same empty list. */
public class EmptyForAll {
    static final class Grid {
        private static final int[] NO_SLOTS = new int[0];

        private final int[][] buckets;
        private final int[] sizes;

        Grid(int cells) {
            buckets = new int[cells][];
            Arrays.fill(buckets, NO_SLOTS);
            sizes = new int[cells];
        }

        void insert(int cell, int slot) {
            int size = sizes[cell];
            if (size == buckets[cell].length) {
                buckets[cell] = Arrays.copyOf(buckets[cell], Math.max(2, 2 * size));
            }
            buckets[cell][size] = slot;
            sizes[cell] = size + 1;
        }

        int sum(int cell) {
            int[] slots = buckets[cell];
            int sum = 0;
            for (int i = 0; i < sizes[cell]; i++) {
                sum += slots[i];
            }
            return sum;
        }

        void forget(int cell) {
            buckets[cell] = NO_SLOTS;
            sizes[cell] = 0;
        }
    }

    record Stop(String name, List<String> lines) {
        static final List<String> NO_LINES = List.of();

        Stop(String name) {
            this(name, NO_LINES);
        }

        String shown() {
            return lines.isEmpty() ? name : name + " " + lines;
        }
    }

    public static void main(String[] args) {
        Grid grid = new Grid(4);
        for (int i = 0; i < 9; i++) {
            grid.insert(i * i % 4, i);
        }
        for (int cell = 0; cell < 4; cell++) {
            System.out.println(cell + ": " + grid.sum(cell) + " in " + grid.buckets[cell].length);
        }
        grid.forget(1);
        grid.insert(1, 40);
        System.out.println(grid.sum(1) + " in " + grid.buckets[1].length);
        List<Stop> stops = new ArrayList<>();
        stops.add(new Stop("Harbour"));
        stops.add(new Stop("Market", List.of("4", "11")));
        stops.add(new Stop("Mill", Stop.NO_LINES));
        for (Stop stop : stops) {
            System.out.println(stop.shown());
        }
    }
}
