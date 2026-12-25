import java.util.*;

/** One value for places in several tables, and pairs that are made and never changed. */
public class SudokuSolver {
    private final int[][] grid = new int[9][9];
    private final boolean[][] rows = new boolean[9][10];
    private final boolean[][] columns = new boolean[9][10];
    private final boolean[][] boxes = new boolean[9][10];
    private int steps;

    SudokuSolver(String puzzle) {
        if (puzzle.length() != 81) throw new IllegalArgumentException("a puzzle has 81 fields, not " + puzzle.length());
        for (int i = 0; i < 81; i++) {
            char c = puzzle.charAt(i);
            if (c != '.') place(i / 9, i % 9, Character.getNumericValue(c));
        }
    }

    private static int box(int row, int column) {
        return row / 3 * 3 + column / 3;
    }

    private boolean fits(int row, int column, int digit) {
        return !rows[row][digit] && !columns[column][digit] && !boxes[box(row, column)][digit];
    }

    private void place(int row, int column, int digit) {
        grid[row][column] = digit;
        rows[row][digit] = columns[column][digit] = boxes[box(row, column)][digit] = true;
    }

    private void clear(int row, int column) {
        int digit = grid[row][column];
        grid[row][column] = 0;
        rows[row][digit] = columns[column][digit] = boxes[box(row, column)][digit] = false;
    }

    private int[] mostConstrained() {
        int[] best = null;
        int fewest = 10;
        for (int row = 0; row < 9; row++) {
            for (int column = 0; column < 9; column++) {
                if (grid[row][column] != 0) continue;
                int options = 0;
                for (int digit = 1; digit <= 9; digit++) {
                    if (fits(row, column, digit)) options++;
                }
                if (options < fewest) {
                    fewest = options;
                    best = new int[] {row, column};
                }
            }
        }
        return best;
    }

    boolean solve() {
        steps++;
        int[] cell = mostConstrained();
        if (cell == null) return true;
        for (int digit = 1; digit <= 9; digit++) {
            if (!fits(cell[0], cell[1], digit)) continue;
            place(cell[0], cell[1], digit);
            if (solve()) return true;
            clear(cell[0], cell[1]);
        }
        return false;
    }

    @Override
    public String toString() {
        StringBuilder out = new StringBuilder();
        for (int row = 0; row < 9; row++) {
            if (row > 0 && row % 3 == 0) out.append("------+-------+------\n");
            for (int column = 0; column < 9; column++) {
                if (column > 0) out.append(column % 3 == 0 ? " | " : " ");
                out.append(grid[row][column] == 0 ? "." : String.valueOf(grid[row][column]));
            }
            out.append('\n');
        }
        return out.toString();
    }

    public static void main(String[] args) {
        List<String> puzzles = List.of(
                "53..7....6..195....98....6.8...6...34..8.3..17...2...6.6....28....419..5....8..79",
                "8..........36......7..9.2...5...7.......457.....1...3...1....68..85...1..9....4..",
                "53..7....6..195....98....6.8...6...34..8.3..17...2...6.6....28....419..5....8..75");
        for (String puzzle : puzzles) {
            SudokuSolver solver = new SudokuSolver(puzzle);
            if (solver.solve()) {
                System.out.print(solver);
                System.out.println("solved in " + solver.steps + " steps");
            } else {
                System.out.println("no solution after " + solver.steps + " steps");
            }
        }
        try {
            new SudokuSolver("123");
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
    }
}
