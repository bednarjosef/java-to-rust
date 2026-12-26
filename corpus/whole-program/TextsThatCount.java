import java.util.ArrayList;
import java.util.List;

public class TextsThatCount {
    static class Token {
        Token next;
        String word;
        int seen;

        Token(String word) {
            this.word = word;
        }

        @Override
        public String toString() {
            seen++;
            return word == null ? null : "<" + word + ">";
        }
    }

    static class Tokens {
        final List<Token> all = new ArrayList<>();
        Token current;

        void add(String word) {
            Token token = new Token(word);
            if (current != null) {
                current.next = token;
            }
            all.add(token);
            current = token;
        }

        String error(String what) {
            return String.format("%s at %s after %d", what, current, all.size());
        }
    }

    public static void main(String[] args) {
        Tokens tokens = new Tokens();
        System.out.println(tokens.error("nothing"));
        tokens.add("one");
        System.out.println(tokens.error("start"));
        tokens.add(args.length > 2 ? "two" : null);
        System.out.println(tokens.error("end"));
        for (Token token = tokens.all.get(0); token != null; token = token.next) {
            System.out.println(token + " " + token.next + " " + token.seen);
        }
    }
}
