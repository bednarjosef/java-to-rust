import java.util.ArrayList;
import java.util.List;

/** Takes lists of words, numbers and texts in quotes apart, with -1 for the end. */
public class EndOfText {
    static class Source {
        private final String text;
        private int at;

        Source(String text) {
            this.text = text;
        }

        int read() {
            return at < text.length() ? text.charAt(at++) : -1;
        }

        int peek() {
            return at < text.length() ? text.charAt(at) : -1;
        }
    }

    static class Parser {
        private final Source source;
        private int current;

        Parser(String text) {
            source = new Source(text);
            step();
        }

        private void step() {
            current = source.read();
        }

        private boolean skip(char c) {
            if (current != c) {
                return false;
            }
            step();
            return true;
        }

        private boolean isSpace() {
            return current == ' ' || current == '\t' || current == '\n';
        }

        private boolean isDigit() {
            return current >= '0' && current <= '9';
        }

        private void skipSpace() {
            while (isSpace()) {
                step();
            }
        }

        List<Object> list() {
            List<Object> all = new ArrayList<>();
            if (!skip('[')) {
                throw new IllegalStateException("no list but " + shown());
            }
            skipSpace();
            while (current != ']') {
                all.add(value());
                skipSpace();
                if (!skip(',') && current != ']') {
                    throw new IllegalStateException("no end but " + shown());
                }
                skipSpace();
            }
            step();
            return all;
        }

        private Object value() {
            switch (current) {
                case '[':
                    return list();
                case '"':
                    return quoted();
                case '-':
                case '0':
                case '1':
                case '2':
                    return number();
                case -1:
                    throw new IllegalStateException("nothing left");
                default:
                    return isDigit() ? number() : word();
            }
        }

        private String quoted() {
            StringBuilder out = new StringBuilder();
            step();
            while (current != '"') {
                if (current < ' ') {
                    throw new IllegalStateException("not in a text: " + shown());
                }
                if (current == '\\') {
                    escape(out);
                } else {
                    out.append((char) current);
                }
                step();
            }
            step();
            return out.toString();
        }

        private void escape(StringBuilder out) {
            step();
            switch (current) {
                case '"':
                case '/':
                case '\\':
                    out.append((char) current);
                    break;
                case 'n':
                    out.append('\n');
                    break;
                case 'x':
                    char[] digits = new char[2];
                    for (int i = 0; i < 2; i++) {
                        step();
                        if (!isHexDigit()) {
                            throw new IllegalStateException("no hexadecimal digit but " + shown());
                        }
                        digits[i] = (char) current;
                    }
                    out.append((char) Integer.parseInt(new String(digits), 16));
                    break;
                default:
                    throw new IllegalStateException("no escape but " + shown());
            }
        }

        private boolean isHexDigit() {
            return current >= '0' && current <= '9' || current >= 'a' && current <= 'f'
                    || current >= 'A' && current <= 'F';
        }

        private int number() {
            int sign = skip('-') ? -1 : 1;
            int n = 0;
            while (isDigit()) {
                n = 10 * n + current - '0';
                step();
            }
            return sign * n;
        }

        private String word() {
            StringBuilder out = new StringBuilder();
            while (Character.isLetter(current) || "_$".indexOf(current) >= 0) {
                out.append((char) current);
                step();
            }
            if (out.length() == 0) {
                throw new IllegalStateException("no word but " + shown());
            }
            return out.toString();
        }

        private String shown() {
            return current == -1 ? "the end" : "'" + (char) current + "'";
        }
    }

    static int vowels(Source in) {
        int found = 0;
        int c;
        while ((c = in.read()) != -1) {
            if (c == 'a' || c == 'e' || c == 'o') {
                found++;
            }
        }
        return found;
    }

    /** Runs of the same letter, counted. */
    static String packed(Source in) {
        StringBuilder out = new StringBuilder();
        for (int c = in.read(); c >= 0; c = in.read()) {
            int n = 1;
            while (in.peek() == c) {
                in.read();
                n++;
            }
            out.append(n).append((char) c);
        }
        return out.toString();
    }

    public static void main(String[] args) {
        for (String text : new String[] {"[1, -25, [a_b, \"x y\"], $]", "[ ]", "7", "[1 2]", "[1", "[\"a", "[?]", "[1,",
            "[\"a\\x41\\n\\\"b\\/\"]", "[\"\\x4g\"]", "[\"\\q\"]", "[\"\\"}) {
            try {
                System.out.println(text + " " + new Parser(text).list());
            } catch (IllegalStateException e) {
                System.out.println(text + " " + e.getMessage());
            }
        }
        System.out.println(vowels(new Source("a shore of sand")) + " " + packed(new Source("aaabccccd")));
    }
}
