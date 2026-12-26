import java.util.*;
import java.util.regex.*;
import java.util.stream.*;

/**
 * Patterns of a class that are put together from its other values, where another class makes an object
 * that all share first.
 */
public class PatternsMadeInOrder {
    static class Given {
        static final Given NONE = new Given(List.of());

        final List<String> all;
        Given next;
        int asked;

        Given(List<String> all) {
            this.all = all;
        }

        String take() {
            asked++;
            return all.isEmpty() ? "?" : all.get((asked - 1) % all.size());
        }
    }

    static class Escapes {
        private static final String ESCAPE =
            Stream.of("^", "$", "\\", ".", "*", "+", "(", ")", "[", "]", "{", "}", "?", "|")
                .map(s -> "(\\" + s + ")")
                .collect(Collectors.joining("|"));
        static final Pattern ESCAPE_PATTERN = Pattern.compile(ESCAPE);

        static String escaped(String s) {
            return ESCAPE_PATTERN.matcher(s).replaceAll("\\\\$0");
        }
    }

    static Pattern words(List<String> all) {
        String each = all.stream().map(Escapes::escaped).collect(Collectors.joining("|"));
        return Pattern.compile("^(" + each + ")");
    }

    static String filled(String text, Given given) {
        Given from = given == null ? Given.NONE : given;
        StringBuilder out = new StringBuilder();
        for (char c : text.toCharArray()) out.append(c == '?' ? from.take() : c);
        from.next = Given.NONE;
        return out + " " + from.asked + " " + from.next.asked;
    }

    public static void main(String[] args) {
        System.out.println(filled("a = ?", null));
        System.out.println(filled("a = ? and b = ? or c = ?", new Given(List.of("1", "2"))));
        System.out.println(filled("? ?", Given.NONE));
        Pattern p = words(List.of("a+b", "$1", "(x)"));
        for (String s : new String[] {"a+b=c", "aab", "$1.50", "(x)y"}) {
            Matcher m = p.matcher(s);
            System.out.println(s + " " + (m.find() ? m.group(1) : "none"));
        }
        System.out.println(Escapes.escaped("1.5*[2]"));
    }
}
