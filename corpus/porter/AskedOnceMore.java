import java.util.ArrayList;
import java.util.List;

/** A reader that gives its last token again and again, next to an iterator that fails at its end. */
public class AskedOnceMore {
    record Token(String text, int at) {
    }

    static class Tokens {
        private static final Token END = new Token("end", -1);
        private final List<Token> all = new ArrayList<>();
        private int at;

        Tokens(String text) {
            int n = 0;
            for (String word : text.split(" ")) {
                all.add(new Token(word, n++));
            }
        }

        boolean hasNext() {
            return at < all.size();
        }

        Token next() {
            return at < all.size() ? all.get(at++) : END;
        }
    }

    static class Ring {
        private final String[] names;
        private int at;

        Ring(String... names) {
            this.names = names;
        }

        boolean hasNext() {
            return at < names.length;
        }

        String next() {
            return names[at++ % names.length];
        }
    }

    static int words(Tokens t) {
        int n = 0;
        while (t.hasNext()) {
            Token one = t.next();
            if (one.text().equals("stop")) {
                break;
            }
            n += one.text().length();
        }
        return n;
    }

    static void read(String text) {
        Tokens t = new Tokens(text);
        System.out.println("letters: " + words(t));
        if (t.hasNext()) {
            Token more = t.next();
            System.out.println("more: " + more.text() + " at " + more.at());
        }
        Token last = t.next();
        System.out.println("last: " + last);
    }

    static void around(Ring r) {
        StringBuilder all = new StringBuilder();
        while (r.hasNext()) {
            String name = r.next();
            all.append(name).append(' ');
        }
        if (r.hasNext()) {
            String name = r.next();
            System.out.println("never: " + name);
        }
        System.out.println(all + "and then " + r.next());
    }

    public static void main(String[] args) {
        read("a bc def");
        read("a stop bc");
        read("a stop b c");
        around(new Ring("x", "y"));
        around(new Ring("z"));
    }
}
