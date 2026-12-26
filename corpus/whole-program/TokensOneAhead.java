import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/** Works out sums that are written as text, one token ahead. */
public class TokensOneAhead {
    enum Kind { NUMBER, NAME, MARK, END }

    static class SumError extends RuntimeException {
        SumError(String message) {
            super(message);
        }
    }

    static class Reader {
        private final String text;
        private final Map<String, Integer> names;
        private int at;
        private int start;
        private Kind kind;
        private String token;

        Reader(String text, Map<String, Integer> names) {
            this.text = text;
            this.names = names;
            next();
        }

        private void next() {
            while (at < text.length() && text.charAt(at) == ' ') {
                at++;
            }
            start = at;
            if (at >= text.length()) {
                kind = Kind.END;
                token = "";
                return;
            }
            char c = text.charAt(at);
            if (Character.isDigit(c)) {
                while (at < text.length() && Character.isDigit(text.charAt(at))) {
                    at++;
                }
                kind = Kind.NUMBER;
            } else if (Character.isLetter(c)) {
                while (at < text.length() && Character.isLetter(text.charAt(at))) {
                    at++;
                }
                kind = Kind.NAME;
            } else {
                at++;
                kind = Kind.MARK;
            }
            token = text.substring(start, at);
        }

        private boolean is(String mark) {
            return kind == Kind.MARK && token.equals(mark);
        }

        int whole() {
            int value = sum();
            if (kind != Kind.END) {
                throw new SumError("cannot read '" + token + "' at " + start);
            }
            return value;
        }

        private int sum() {
            int value = product();
            while (is("+") || is("-")) {
                boolean plus = is("+");
                next();
                int right = product();
                value = plus ? value + right : value - right;
            }
            return value;
        }

        private int product() {
            int value = one();
            while (is("*")) {
                next();
                value *= one();
            }
            return value;
        }

        private int one() {
            if (is("(")) {
                next();
                int value = sum();
                if (!is(")")) {
                    throw new SumError("wants ')' but finds '" + token + "'");
                }
                next();
                return value;
            }
            String word = token;
            switch (kind) {
                case NUMBER:
                    next();
                    return Integer.parseInt(word);
                case NAME:
                    next();
                    Integer value = names.get(word);
                    if (value == null) {
                        throw new SumError("knows no " + word);
                    }
                    return value;
                default:
                    throw new SumError("wants a value but finds '" + token + "'");
            }
        }
    }

    /** Goes along a line of marks, and stands on the first one as soon as it is there. */
    static class Walk {
        private final String line;
        private int at = -1;
        private Kind under;
        private String seen;

        private Walk(String line) {
            this.line = line;
        }

        static Walk along(String line) {
            Walk walk = new Walk(line);
            walk.step();
            return walk;
        }

        boolean step() {
            at++;
            if (at >= line.length()) {
                under = Kind.END;
                seen = null;
                return false;
            }
            char c = line.charAt(at);
            switch (c) {
                case '.':
                case '-':
                    under = Kind.MARK;
                    break;
                default:
                    under = Character.isDigit(c) ? Kind.NUMBER : Kind.NAME;
                    break;
            }
            seen = seen == null ? "" + c : seen + c;
            return true;
        }
    }

    static String walked(String line) {
        Walk walk = Walk.along(line);
        StringBuilder out = new StringBuilder();
        while (walk.under != Kind.END) {
            out.append(walk.under).append(' ').append(walk.seen).append(';');
            walk.step();
        }
        return out + " " + walk.under + " " + walk.seen;
    }

    public static void main(String[] args) {
        Map<String, Integer> names = Map.of("a", 7, "week", 24);
        System.out.println(walked("a-1."));
        System.out.println(walked(""));
        List<String> texts = new ArrayList<>(List.of("1 + 2 * 3", "(a + 1) * week", "2 * (3 - 4", "b + 1", "4 5", "", "+"));
        for (String text : texts) {
            try {
                System.out.println(text + " = " + new Reader(text, names).whole());
            } catch (SumError e) {
                System.out.println("'" + text + "' " + e.getMessage());
            }
        }
    }
}
