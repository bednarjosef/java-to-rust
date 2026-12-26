/** Reads a text by its code points, each kept as the number that it is, and counts what it finds. */
public class CodePointReader {
    private final String text;
    private int at;
    private int current;
    private int before = ' ';

    CodePointReader(String text) {
        this.text = text;
        next();
    }

    private void next() {
        before = current;
        current = at < text.length() ? text.charAt(at) : 0;
        at++;
    }

    private boolean starts(int c) {
        return Character.isUpperCase(c) && !Character.isLetter(before);
    }

    /** What stands for the character in a name: itself in lower case, or a line for all else. */
    private static int plain(int c) {
        return Character.isLetterOrDigit(c) ? Character.toLowerCase(c) : '_';
    }

    String names() {
        StringBuilder out = new StringBuilder();
        while (current != 0) {
            if (starts(current)) {
                out.append('<').appendCodePoint(plain(current)).append('>');
            } else {
                out.appendCodePoint(plain(current));
            }
            next();
        }
        return out.toString();
    }

    /** Numbers that are none of a character are counted as such. */
    static int spaces(int[] numbers) {
        int n = 0;
        for (int c : numbers) {
            if (Character.isWhitespace(c)) {
                n++;
            }
        }
        return n;
    }

    static String shifted(int first, int by) {
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < 3; i++) {
            out.appendCodePoint(first + by * i);
        }
        return out.toString();
    }

    public static void main(String[] args) {
        System.out.println(new CodePointReader("The Quick brown Fox, 2 of them").names());
        System.out.println(spaces(new int[] {32, -1, 9, 65, -2, 10}));
        System.out.println(shifted(0x1F600, 2) + shifted('a', 3 + args.length));
        System.out.println(new String(Character.toChars(0x1F680)) + Character.toString(0x41 + args.length));
    }
}
