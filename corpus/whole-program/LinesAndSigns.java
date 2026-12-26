import java.io.BufferedReader;
import java.io.IOException;
import java.io.Reader;
import java.io.StringReader;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;

/** Names of numbers are read line by line, and a text with them character by character. */
public class LinesAndSigns {
    private static final String NAMES = "one=1\ntwo=2\n\n# more than two\nmany=100\n";

    static Map<String, Integer> names() {
        Map<String, Integer> names = new TreeMap<>();
        try (BufferedReader reader = new BufferedReader(new StringReader(NAMES))) {
            String line;
            while ((line = reader.readLine()) != null) {
                if (line.isEmpty() || line.charAt(0) == '#') {
                    continue;
                }
                int equal = line.indexOf('=');
                names.put(line.substring(0, equal), Integer.parseInt(line.substring(equal + 1)));
            }
        } catch (IOException e) {
            throw new IllegalStateException("no names", e);
        }
        return names;
    }

    /** The words of what it reads, one after the other. */
    static class Words {
        private final Reader from;
        private int next;

        Words(Reader from) throws IOException {
            this.from = from;
            next = from.read();
        }

        String word() throws IOException {
            while (next == ' ') {
                next = from.read();
            }
            StringBuilder out = new StringBuilder();
            while (next != -1 && next != ' ') {
                out.append((char) next);
                next = from.read();
            }
            return out.length() == 0 ? null : out.toString();
        }
    }

    /** A line that ends with a full stop, and starts with a capital letter. */
    static String sentence(List<String> words) {
        StringBuilder out = new StringBuilder();
        for (String word : words) {
            int length = word.length();
            if (length != 0) {
                char last = word.charAt(length - 1);
                out.append(last == ',' ? word.substring(0, length - 1) : word).append(' ');
            }
        }
        String text = out.toString().trim();
        if (text.length() > 0 && text.charAt(text.length() - 1) != '.') {
            text += '.';
        }
        return text.isEmpty() || !Character.isLowerCase(text.charAt(0)) ? text
                : Character.toUpperCase(text.charAt(0)) + text.substring(1);
    }

    static String between(char from, char to) {
        StringBuilder out = new StringBuilder();
        for (char c = from; c <= to; c++) {
            out.append(c);
        }
        return out.toString();
    }

    static char end = '-';

    static void note(String text) {
        int length = text.length();
        if (length != 0) {
            end = text.charAt(length - 1);
        }
    }

    public static void main(String[] args) throws IOException {
        Map<String, Integer> names = names();
        System.out.println(names);
        Words words = new Words(new StringReader("one and  two, but not many"));
        List<String> all = new ArrayList<>();
        int sum = 0;
        for (String word = words.word(); word != null; word = words.word()) {
            sum += names.getOrDefault(word, 0);
            all.add(word);
        }
        System.out.println(sum + " in " + all);
        System.out.println(sentence(all));
        System.out.println(sentence(List.of()) + "|" + sentence(List.of("Well.")));
        System.out.println(between('a', 'g') + between('x', 'x') + between('b', 'a'));
        note("");
        System.out.print(end);
        note("caf\u00e9");
        System.out.println(end);
    }
}
