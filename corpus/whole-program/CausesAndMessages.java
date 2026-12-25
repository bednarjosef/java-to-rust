import java.io.IOException;
import java.io.UncheckedIOException;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

public class CausesAndMessages {
    private final Map<String, String> values = new HashMap<>();
    private int asked;
    private int at;

    String get(String name) throws IOException {
        asked++;
        String found = values.get(name);
        if (found == null) {
            throw new IOException(String.format("Nothing for [%s, %<s]", name));
        }
        return found;
    }

    String next(List<String> items) {
        return items.get(at++);
    }

    int sum(String... names) {
        int sum = 0;
        try {
            for (String n : names) {
                sum += Integer.parseInt(get(n));
            }
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
        return sum;
    }

    public static void main(String[] args) {
        CausesAndMessages m = new CausesAndMessages();
        m.values.put("a", "12");
        m.values.put("b", "x");
        System.out.println(m.sum("a", "a"));
        try {
            System.out.println(m.sum("a", "b"));
        } catch (NumberFormatException e) {
            System.out.println(e.getMessage() + " " + m.asked);
        }
        try {
            System.out.println(m.sum("c"));
        } catch (UncheckedIOException e) {
            System.out.println(e.getMessage() + " / " + e.getCause().getMessage());
        }
        List<String> items = List.of("one", "two");
        try {
            while (true) {
                System.out.println(m.next(items) + " " + m.at);
            }
        } catch (IndexOutOfBoundsException e) {
            System.out.println("no more after " + m.at);
        }
    }
}
