import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** Lists that the library goes over where the program has things of its own to go over, and a class that
 * is called like one of the library's. */
public class JoinedBesideOwn {
    /** A pattern with the text that it is made of. */
    static final class Regex {
        private final Pattern pattern;
        private final String text;

        private Regex(Pattern pattern, String text) {
            this.pattern = pattern;
            this.text = text;
        }

        static Regex compile(String text) {
            return new Regex(Pattern.compile(text), text);
        }

        Matcher matcher(CharSequence input) {
            return pattern.matcher(input);
        }

        @Override
        public String toString() {
            return text;
        }
    }

    static final class Path implements Iterable<String> {
        private final List<String> parts = new ArrayList<>();

        Path(String text) {
            for (String part : text.split("/")) {
                if (part.equals("..") && !parts.isEmpty()) {
                    parts.remove(parts.size() - 1);
                } else if (!part.equals(".")) {
                    parts.add(part);
                }
            }
        }

        @Override
        public Iterator<String> iterator() {
            return parts.iterator();
        }

        @Override
        public String toString() {
            return String.join("/", parts);
        }
    }

    static int longest(Iterable<String> texts) {
        int longest = 0;
        for (String text : texts) {
            longest = Math.max(longest, text.length());
        }
        return longest;
    }

    static String matching(Iterable<String> texts, Regex regex) {
        List<String> out = new ArrayList<>();
        for (String text : texts) {
            Matcher matcher = regex.matcher(text);
            if (matcher.find()) {
                out.add(matcher.group(1));
            }
        }
        return regex + ": " + String.join(", ", out);
    }

    public static void main(String[] args) {
        Path path = new Path("a/./b/../longer/c2");
        List<String> words = List.of("one1", "two22", "three");
        System.out.println(path + " " + longest(path) + " " + longest(words));
        System.out.println(matching(path, Regex.compile("([a-z])\\d")));
        System.out.println(matching(words, Regex.compile("(\\d+)$")));
    }
}
