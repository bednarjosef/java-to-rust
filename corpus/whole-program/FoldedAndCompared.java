import java.util.List;
import java.util.Objects;
import java.util.Optional;
import java.util.stream.IntStream;
import java.util.stream.Stream;

/** Folds into something of another kind, and compares arrays by all that is in them. */
public class FoldedAndCompared {
    static List<Integer> lastTwo(int n) {
        return Stream.iterate(n, x -> x > 0, x -> x - 1)
                .reduce(List.of(0, 1), (pair, x) -> List.of(pair.get(1), pair.get(0) + pair.get(1)), (a, b) -> a);
    }

    static int letters(List<String> words) {
        return words.stream().reduce(0, (sum, word) -> sum + word.length(), Integer::sum);
    }

    static Optional<String[][]> table(int rows, int columns) {
        if (rows < 1 || columns < 1) {
            return Optional.empty();
        }
        String[][] cells = new String[rows][columns];
        for (int i = 0; i < rows; i++) {
            for (int j = 0; j < columns; j++) {
                cells[i][j] = i + ":" + j;
            }
        }
        return Optional.of(cells);
    }

    static Optional<int[]> squares(int n) {
        int[] squares = IntStream.range(0, n).map(i -> i * i).toArray();
        return squares.length == 0 ? Optional.empty() : Optional.of(squares);
    }

    public static void main(String[] args) {
        System.out.println(lastTwo(10) + " " + letters(List.of("one", "three", "")));
        String[][] expected = {{"0:0", "0:1"}, {"1:0", "1:1"}};
        System.out.println(Objects.deepEquals(table(2, 2).get(), expected) + " "
                + Objects.deepEquals(table(1, 2).get(), expected) + " " + table(0, 3).isPresent());
        System.out.println(squares(4).map(s -> s[3]).orElse(-1) + " " + squares(0).map(s -> s.length).orElse(-1));
        System.out.println(Objects.deepEquals(squares(3).orElseThrow(), new int[] {0, 1, 4}));
    }
}
