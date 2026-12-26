import java.util.ArrayList;
import java.util.List;

/** Lines whose start or end says what the rest of them is. */
public class StartsAndRests {
    private static final String COMMENT = "//";

    record Option(String name, String value) {
    }

    static Option option(String arg) {
        if (arg.startsWith("--")) {
            String body = arg.substring(2);
            int at = body.indexOf('=');
            return at < 0 ? new Option(body, "true") : new Option(body.substring(0, at), body.substring(at + 1));
        } else if (arg.startsWith("-") && arg.length() > 1) {
            return new Option(arg.substring(1), "short");
        } else if (arg.endsWith("!")) {
            return new Option(arg.substring(0, arg.length() - 1), "loud");
        }
        return new Option("", arg);
    }

    static int seconds(String time) {
        if (time.endsWith("ms")) {
            return Integer.parseInt(time.substring(0, time.length() - 2)) / 1000;
        }
        if (time.endsWith("min")) {
            return Integer.parseInt(time.substring(0, time.length() - 3)) * 60;
        }
        if (!time.endsWith("s")) {
            throw new IllegalArgumentException("no unit in " + time);
        }
        return Integer.parseInt(time.substring(0, time.length() - 1));
    }

    static List<String> comments(List<String> lines) {
        List<String> found = new ArrayList<>();
        for (String line : lines) {
            if (!line.startsWith(COMMENT)) {
                continue;
            }
            String text = line.substring(COMMENT.length()).trim();
            if (!text.isEmpty()) {
                found.add(text);
            }
        }
        return found;
    }

    /** The start is the same, but what is taken off is not as long. */
    static String half(String word) {
        if (word.startsWith("un")) {
            return word.substring(1);
        }
        return word;
    }

    public static void main(String[] args) {
        for (String arg : List.of("--level=3", "--quiet", "-v", "-", "now!", "file.txt", "--a=b=c")) {
            Option option = option(arg);
            System.out.println(option.name() + " -> " + option.value());
        }
        for (String time : List.of("2500ms", "3min", "45s")) {
            System.out.println(seconds(time));
        }
        try {
            System.out.println(seconds("12h"));
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
        System.out.println(comments(List.of("// first", "int x;", "//", "//second ", "return; // no")));
        System.out.println(half("undo") + " " + half("redo"));
    }
}
