import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.List;

/** Small arrays that stand for a few values, whose elements get their names right away. */
public class SmallArraysByName {
    private static final int[][] STEPS = {{1, 0}, {0, 1}, {-1, 0}, {0, -1}};

    /** How far it is from the first corner to the last one, or -1. */
    static int distance(String[] map) {
        int rows = map.length;
        int columns = map[0].length();
        boolean[][] seen = new boolean[rows][columns];
        Deque<int[]> open = new ArrayDeque<>();
        open.add(new int[] {0, 0, 0});
        seen[0][0] = true;
        while (!open.isEmpty()) {
            int[] place = open.poll();
            int row = place[0];
            int column = place[1];
            int far = place[2];
            if (row == rows - 1 && column == columns - 1) {
                return far;
            }
            for (int[] step : STEPS) {
                int down = step[0];
                int right = step[1];
                int r = row + down;
                int c = column + right;
                if (r >= 0 && r < rows && c >= 0 && c < columns && map[r].charAt(c) == '.' && !seen[r][c]) {
                    seen[r][c] = true;
                    open.add(new int[] {r, c, far + 1});
                }
            }
        }
        return -1;
    }

    /** The first one is changed on the way. */
    static int area(List<int[]> boxes) {
        int area = 0;
        for (int[] box : boxes) {
            int width = box[0];
            int height = box[1];
            if (width < 0) {
                width = -width;
            }
            area += width * height;
        }
        return area;
    }

    /** The whole array goes on. */
    static List<int[]> wide(List<int[]> boxes) {
        List<int[]> wide = new ArrayList<>();
        for (int[] box : boxes) {
            int width = box[0];
            int height = box[1];
            if (width > height) {
                wide.add(box);
            }
        }
        return wide;
    }

    /** Arrays of any length. */
    static int firsts(int[][] rows) {
        int sum = 0;
        for (int[] row : rows) {
            int first = row[0];
            int second = row[1];
            sum += first * second;
        }
        return sum;
    }

    static double way(double[][] points) {
        double way = 0;
        for (int i = 1; i < points.length; i++) {
            double[] from = points[i - 1];
            double[] to = points[i];
            double x = from[0];
            double y = from[1];
            way += Math.hypot(to[0] - x, to[1] - y);
        }
        return way;
    }

    public static void main(String[] args) {
        System.out.println(distance(new String[] {"..#", "#..", "##."}) + " " + distance(new String[] {".#", "#."}));
        List<int[]> boxes = new ArrayList<>(List.of(new int[] {3, 2, 9}, new int[] {-1, 4, 8}));
        System.out.println(area(boxes) + " " + wide(boxes).size() + " " + boxes.get(1)[0]);
        System.out.println(firsts(new int[][] {{2, 3}, {4, 5, 6}, {1, 1, 1, 1}}));
        System.out.println(way(new double[][] {{0, 0}, {3, 4}, {3, 5}}));
    }
}
