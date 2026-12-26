import java.util.Arrays;
import java.util.List;
import java.util.stream.Stream;

/** Values of any kind that are asked whether they are numbers, and arrays given for a list of values. */
public class NumbersAmong {
    static String quoted(Object value) {
        boolean quote = !(value instanceof Number);
        String text = String.valueOf(value);
        return quote ? "'" + text + "'" : text;
    }

    static String row(Object... values) {
        StringBuilder out = new StringBuilder();
        for (Object value : values) {
            if (out.length() > 0) {
                out.append(',');
            }
            out.append(quoted(value));
        }
        return out.toString();
    }

    static int total(List<Object> values) {
        int sum = 0;
        for (Object value : values) {
            if (value instanceof Number n) {
                sum += n.intValue();
            } else if (value instanceof CharSequence s) {
                sum += s.length();
            }
        }
        return sum;
    }

    static final class Row {
        private final String[] cells;

        Row(String... cells) {
            this.cells = cells;
        }

        List<String> cells() {
            return stream().toList();
        }

        Stream<String> stream() {
            return Stream.of(cells);
        }
    }

    public static void main(String[] args) {
        System.out.println(row("a", 1, 2.5, null, true, 7L));
        String[] names = {"x", "y"};
        System.out.println(row((Object[]) names));
        System.out.println(total(List.of("four", 3, 2.9, 'c')));
        System.out.println(total(Arrays.asList(1L, "z")));
        System.out.println(new Row("p", "q").cells());
    }
}
