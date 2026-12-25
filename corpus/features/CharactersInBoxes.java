/** Characters and numbers that may be missing, tested under a name. */
public class CharactersInBoxes {
    static final Character QUOTE = Character.valueOf('"');
    static final Integer WIDTH = Integer.valueOf(7);

    static final class Pen {
        private final Character mark;
        private final Integer size;
        Pen(Character mark, Integer size) { this.mark = mark; this.size = size; }
        boolean isMarked() { return mark != null; }
        Character getMark() { return mark; }

        void twice(StringBuilder out) {
            final char quote = mark.charValue();
            out.append(quote);
            out.append(quote);
        }

        int count(String text) {
            final boolean marked = isMarked();
            final char mark = marked ? getMark().charValue() : 0;
            final boolean sized = size != null;
            final int most = sized ? size.intValue() : 100;
            int n = 0;
            for (int i = 0; i < text.length() && n < most; i++) {
                final char c = text.charAt(i);
                if (marked && c == mark || c == 'x') {
                    n++;
                }
            }
            return n;
        }
    }

    public static void main(String[] args) {
        StringBuilder out = new StringBuilder();
        Pen pen = new Pen(QUOTE, WIDTH);
        pen.twice(out);
        System.out.println(out + " " + pen.count("a\"xb\"") + " " + new Pen(null, null).count("ax\"") + new Pen('q', 1).count("qqq"));
    }
}
