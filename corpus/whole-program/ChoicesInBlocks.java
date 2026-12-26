import java.util.ArrayList;
import java.util.List;

/** Values that a block works out on several ways, some of which are done early. */
public class ChoicesInBlocks {
    enum Kind { LETTER, NUMBER, BOX }

    static String label(Kind kind, int size, List<String> notes) {
        return switch (kind) {
            case LETTER -> {
                if (size < 0) {
                    yield "no letter";
                }
                notes.add("a letter of " + size);
                yield "letter " + size;
            }
            case NUMBER -> {
                if (size > 9) {
                    notes.add("two digits");
                    yield "large";
                }
                if (size == 0) {
                    yield "none";
                }
                notes.add("one digit");
                yield "small";
            }
            case BOX -> "box";
        };
    }

    static int weight(String text) {
        int sum = switch (text.length()) {
            case 0 -> 0;
            case 1, 2 -> {
                int first = text.charAt(0);
                if (first >= 'a') {
                    yield first - 'a' + 1;
                }
                yield first;
            }
            default -> {
                int all = 0;
                for (char c : text.toCharArray()) {
                    all += c == ' ' ? 0 : 1;
                }
                yield all > 5 ? all * 2 : all;
            }
        };
        return sum + 1;
    }

    static String firstLong(List<String> words, int least) {
        String found = null;
        search: {
            for (String word : words) {
                if (word.length() >= least) {
                    found = word;
                    break search;
                }
            }
            found = "nothing of " + least;
        }
        return found;
    }

    public static void main(String[] args) {
        List<String> notes = new ArrayList<>();
        for (Kind kind : Kind.values()) {
            for (int size : new int[] {-1, 0, 4, 12}) {
                System.out.println(kind + " " + size + ": " + label(kind, size, notes));
            }
        }
        System.out.println(notes);
        for (String text : List.of("", "a", "Zb", "a b c", "seven letters")) {
            System.out.println(weight(text));
        }
        List<String> words = List.of("one", "three", "seventeen");
        System.out.println(firstLong(words, 4) + ", " + firstLong(words, 6) + ", " + firstLong(words, 20));
    }
}
