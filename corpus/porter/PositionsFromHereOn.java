import java.util.*;

public class PositionsFromHereOn {
    static final int[][] STEPS = {{0, 1}, {1, 0}, {0, -1}, {-1, 0}};

    static int[][] far(char[][] map, int row, int column) {
        int rows = map.length;
        int columns = map[0].length;
        int[][] far = new int[rows][columns];
        for (int[] line : far) {
            Arrays.fill(line, -1);
        }
        Deque<int[]> next = new ArrayDeque<>();
        next.add(new int[] {row, column});
        far[row][column] = 0;
        while (!next.isEmpty()) {
            int[] at = next.poll();
            for (int[] step : STEPS) {
                int r = at[0] + step[0];
                int c = at[1] + step[1];
                if (r < 0 || r >= rows || c < 0 || c >= columns || map[r][c] == '#' || far[r][c] >= 0) {
                    continue;
                }
                far[r][c] = far[at[0]][at[1]] + 1;
                next.add(new int[] {r, c});
            }
        }
        return far;
    }

    static int fill(char[][] map, int r, int c) {
        if (r < 0 || c < 0 || r >= map.length || c >= map[r].length) {
            return 0;
        }
        if (map[r][c] != '.') {
            return 0;
        }
        map[r][c] = '~';
        return 1 + fill(map, r + 1, c) + fill(map, r - 1, c) + fill(map, r, c + 1) + fill(map, r, c - 1);
    }

    static int around(int[][] grid, int row, int column) {
        int sum = 0;
        for (int dr = -1; dr <= 1; dr++) {
            for (int dc = -1; dc <= 1; dc++) {
                int r = row + dr;
                int c = column + dc;
                if (r >= 0 && c >= 0 && r < grid.length && c < grid[r].length) {
                    sum += grid[r][c];
                    grid[r][c]++;
                }
            }
        }
        return sum;
    }

    static class Store {
        private final String[] slots = new String[4];
        private int asked;

        /** What is negative is told apart from what is too large. */
        String swap(int slot, String with) {
            asked++;
            if (slot < 0) {
                return "below " + slot;
            }
            if (slot >= slots.length) {
                return "above " + slot;
            }
            String old = slots[slot];
            slots[slot] = with;
            return slot + " " + old + " " + slots[slot].length();
        }

        /** Nothing says that it is not negative. */
        String unasked(int slot) {
            try {
                return slots[slot] + slots[slot];
            } catch (ArrayIndexOutOfBoundsException e) {
                return "no slot " + slot;
            }
        }
    }

    public static void main(String[] args) {
        String[] lines = {"..#.", ".##.", "....", "#..#"};
        char[][] map = new char[lines.length][];
        for (int i = 0; i < lines.length; i++) {
            map[i] = lines[i].toCharArray();
        }
        for (int[] line : far(map, 0, 0)) {
            System.out.println(Arrays.toString(line));
        }
        System.out.println(fill(map, -1, 0) + " " + fill(map, 0, 4) + " " + fill(map, 0, 0) + " " + fill(map, 0, 0));
        for (char[] line : map) {
            System.out.println(new String(line));
        }
        int[][] grid = {{1, 2, 3}, {4}, {}, {5, 6}};
        System.out.println(around(grid, 0, 0) + " " + around(grid, 3, 2) + " " + around(grid, -1, -1) + " "
            + around(grid, -2, 0) + " " + around(grid, 1, 1));
        System.out.println(Arrays.deepToString(grid));
        Store store = new Store();
        for (int slot : new int[] {0, 3, 4, -1, 0, Integer.MAX_VALUE, Integer.MIN_VALUE}) {
            System.out.println(store.swap(slot, "s" + slot) + ", " + store.unasked(slot));
        }
        System.out.println(store.asked);
    }
}
