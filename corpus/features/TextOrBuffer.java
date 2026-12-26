/** A field that shows the text being built up, or a finished one instead of it. */
public class TextOrBuffer {
    static final class Token {
        final StringBuilder buffer = new StringBuilder();
        CharSequence content = buffer;
        int kind;

        void reset() {
            content = buffer;
            buffer.setLength(0);
            kind = 0;
        }

        @Override
        public String toString() {
            return kind + "[" + content.toString() + "]";
        }
    }

    static final class Lexer {
        private final String text;
        private int at;

        Lexer(String text) {
            this.text = text;
        }

        boolean next(Token token) {
            token.reset();
            if (at >= text.length()) {
                return false;
            }
            if (text.charAt(at) == '"') {
                at++;
                while (at < text.length() && text.charAt(at) != '"') {
                    if (text.charAt(at) == '\\') {
                        at++;
                    }
                    token.buffer.append(text.charAt(at++));
                }
                at++;
                token.kind = 1;
                return true;
            }
            int start = at;
            while (at < text.length() && text.charAt(at) != ' ') {
                at++;
            }
            token.content = start == at ? "" : text.substring(start, at);
            token.kind = 2;
            at++;
            return true;
        }
    }

    public static void main(String[] args) {
        Lexer lexer = new Lexer("plain \"quoted \\\" text\" 12  end");
        Token token = new Token();
        StringBuilder all = new StringBuilder();
        while (lexer.next(token)) {
            System.out.println(token + " " + token.content.length());
            all.append(token.content).append('|');
        }
        System.out.println(all);
    }
}
