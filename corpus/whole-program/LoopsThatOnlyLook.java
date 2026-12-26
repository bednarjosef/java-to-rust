import java.util.ArrayList;
import java.util.List;

/** Loops that do nothing but look whether a function has to leave, and the ones around them. */
public class LoopsThatOnlyLook {
    static boolean isSquare(int[][] rows) {
        for (int[] row : rows) {
            if (row.length != rows.length) {
                return false;
            }
        }
        return rows[0][0] > 0;
    }

    static int sum(int[] numbers) {
        for (int number : numbers) {
            if (number < 0) {
                throw new IllegalArgumentException("there is a number below 0");
            }
        }
        int sum = 0;
        for (int number : numbers) {
            sum += number;
        }
        return sum;
    }

    static void greet(List<String> names) {
        for (String name : names) {
            if (name.isEmpty()) {
                return;
            }
        }
        System.out.println("hello, " + String.join(" and ", names));
    }

    /** What it says is about the one that it found. */
    static String check(List<String> names) {
        for (String name : names) {
            if (name.length() > 5) {
                return name + " is too long";
            }
        }
        return "fine: " + names.size();
    }

    /** Where nothing can be found, nothing is looked at. */
    static boolean hasPair(int[] numbers, int sum) {
        if (numbers.length > 1) {
            List<Integer> before = new ArrayList<>();
            for (int number : numbers) {
                if (before.contains(sum - number)) {
                    return true;
                }
                before.add(number);
            }
        }
        return false;
    }

    static boolean hasZero(int[][] rows, int least) {
        if (rows.length >= least) {
            for (int[] row : rows) {
                if (row[0] == 0) {
                    return true;
                }
            }
        }
        return false;
    }

    static int asked;

    static boolean ask(int number) {
        asked++;
        return number > 2;
    }

    /** It does not ask on after it has its answer. */
    static String asks(int[] numbers) {
        for (int number : numbers) {
            if (ask(number)) {
                return "one after " + asked;
            }
        }
        asked += 100;
        return "none after " + asked;
    }

    static int below(int[][] rows, int limit) {
        for (int i = 0; i < rows.length; i++) {
            for (int j = 0; j < rows[i].length; j++) {
                if (rows[i][j] >= limit) {
                    return -1;
                }
            }
        }
        return rows.length * limit;
    }

    public static void main(String[] args) {
        int[][] square = {{1, 2}, {0, 4}};
        System.out.println(isSquare(square) + " " + isSquare(new int[][] {{1, 2}, {3}}));
        System.out.println(sum(new int[] {1, 2, 3}));
        try {
            sum(new int[] {1, -2});
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
        greet(List.of("Ada", "Bob"));
        greet(List.of("Ada", ""));
        System.out.println(check(List.of("Ada", "Bob")) + ", " + check(List.of("Bob", "Dorothea")));
        System.out.println(hasPair(new int[] {1, 5, 3}, 8) + " " + hasPair(new int[] {4}, 8));
        System.out.println(hasZero(square, 2) + " " + hasZero(square, 3));
        System.out.println(asks(new int[] {1, 2, 3, 4}) + ", " + asks(new int[] {1, 2}));
        System.out.println(below(square, 5) + " " + below(square, 4));
    }
}
