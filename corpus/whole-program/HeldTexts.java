import java.util.ArrayList;
import java.util.List;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.stream.Collectors;
import java.util.stream.Stream;

/** Finds the parts of a line with patterns that are put together at run time, some of which look back. */
public class HeldTexts {
    enum Kind {
        TEXT, WORD, NUMBER, OTHER
    }

    record Part(Kind kind, String text) {
        @Override
        public String toString() {
            return kind.name().toLowerCase() + "<" + text + ">";
        }
    }

    private final Pattern texts;
    private final Pattern words;
    private final Pattern numbers = Pattern.compile("^[0-9]+(\\.[0-9]+)?\\b");

    HeldTexts(List<String> quotes, List<String> words) {
        this.texts = Pattern.compile("^(" + quotes.stream().map(HeldTexts::between).collect(Collectors.joining("|")) + ")");
        this.words = Pattern.compile(
            "^(" + words.stream().map(Pattern::quote).collect(Collectors.joining("|")) + ")(?![a-z_])");
    }

    private static String between(String quote) {
        if (quote.equals("$")) {
            return "(?<mark>\\$\\w*\\$)[\\s\\S]*?\\k<mark>";
        }
        String q = Pattern.quote(quote);
        return q + "[^" + quote + "]*" + q;
    }

    private static String first(Pattern pattern, String line) {
        Matcher m = pattern.matcher(line);
        return m.find() ? m.group() : null;
    }

    private Part next(String line) {
        String found = first(texts, line);
        if (found != null) {
            return new Part(Kind.TEXT, found);
        }
        found = first(words, line);
        if (found != null) {
            return new Part(Kind.WORD, found);
        }
        found = first(numbers, line);
        if (found != null) {
            return new Part(Kind.NUMBER, found);
        }
        return new Part(Kind.OTHER, line.substring(0, 1));
    }

    List<Part> parts(String line) {
        List<Part> out = new ArrayList<>();
        String rest = line;
        while (!rest.isEmpty()) {
            Part part = next(rest);
            out.add(part);
            rest = rest.substring(part.text().length()).trim();
        }
        return out;
    }

    public static void main(String[] args) {
        HeldTexts all = new HeldTexts(List.of("'", "\"", "$"), List.of("select", "from", "sel"));
        Stream.of(
                "select 'a b' from \"t x\"",
                "selects 12.50 sel",
                "from $tag$ it's $$ here $tag$ 7",
                "$$ plain $$ selector")
            .forEach(line -> System.out.println(all.parts(line)));
    }
}
