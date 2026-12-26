import java.util.ArrayList;
import java.util.List;
import java.util.regex.Pattern;
import java.util.stream.Collectors;
import java.util.stream.Stream;

/** Statics whose first values take others: a pattern of a text, a table's size, what is noted down. */
public class StaticsMadeOfStatics {
    private static final String SPECIAL =
        Stream.of("^", "$", "\\", ".", "*", "+", "?", "(", ")", "[", "]", "|").map(s -> "(\\" + s + ")").collect(Collectors.joining("|"));
    private static final Pattern SPECIAL_PATTERN = Pattern.compile(SPECIAL);
    private static final List<String> SEEN = new ArrayList<>();
    private static int size = Integer.parseInt("12");
    private static int[] counts = new int[size * 2];

    static String escaped(String text) {
        SEEN.add(text);
        size++;
        counts[text.length() % counts.length]++;
        return SPECIAL_PATTERN.matcher(text).replaceAll("\\\\$0");
    }

    public static void main(String[] args) {
        System.out.println(escaped("a.b*c"));
        System.out.println(escaped("(x|y)[0]"));
        System.out.println(escaped("plain"));
        System.out.println(SEEN + " " + size + " " + counts.length + " " + counts[5] + " " + counts[8]);
    }
}
