import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.List;

/** Loops that ask for the next one at their end, as programs in older languages do. */
public class NextAtTheEnd {
    private final String text;
    private int at;

    NextAtTheEnd(String text) {
        this.text = text;
    }

    int read() {
        return at < text.length() ? text.charAt(at++) : -1;
    }

    String word() {
        while (at < text.length() && text.charAt(at) == ' ') {
            at++;
        }
        if (at == text.length()) {
            return null;
        }
        int start = at;
        while (at < text.length() && text.charAt(at) != ' ') {
            at++;
        }
        return text.substring(start, at);
    }

    static int vowels(String text) {
        NextAtTheEnd in = new NextAtTheEnd(text);
        int found = 0;
        int c = in.read();
        while (c != -1) {
            if ("aeiou".indexOf(c) >= 0) {
                found++;
            }
            c = in.read();
        }
        return found;
    }

    static List<String> words(String text) {
        NextAtTheEnd in = new NextAtTheEnd(text);
        List<String> all = new ArrayList<>();
        for (String word = in.word(); word != null; word = in.word()) {
            all.add(word.toUpperCase());
        }
        return all;
    }

    static int longest(String text) {
        NextAtTheEnd in = new NextAtTheEnd(text);
        int most = 0;
        String word = in.word();
        while (word != null) {
            String next = in.word();
            if (next != null && word.length() + next.length() > most) {
                most = word.length() + next.length();
            }
            word = next;
        }
        return most;
    }

    static int sum(Deque<Integer> left) {
        int sum = 0;
        Integer n = left.poll();
        while (n != null) {
            if (n > 3) {
                left.add(n / 2);
            }
            sum += n;
            n = left.poll();
        }
        return sum;
    }

    static String upTo(String text, char end) {
        NextAtTheEnd in = new NextAtTheEnd(text);
        StringBuilder out = new StringBuilder();
        int c = in.read();
        while (c != -1 && c != end) {
            out.append((char) c);
            c = in.read();
        }
        return out + (c == -1 ? "." : "!");
    }

    public static void main(String[] args) {
        String text = "the quick brown fox jumps over";
        System.out.println(vowels(text) + " " + words(text) + " " + longest(text));
        System.out.println(sum(new ArrayDeque<>(List.of(9, 2, 7))) + " " + upTo(text, 'q') + upTo(text, 'z'));
    }
}
