/** What kinds of characters a text has, and the words of it with a capital each. */
public class KindsOfCharacters {
    static boolean punctuation(int code) {
        switch (Character.getType(code)) {
            case Character.CONNECTOR_PUNCTUATION:
            case Character.DASH_PUNCTUATION:
            case Character.START_PUNCTUATION:
            case Character.END_PUNCTUATION:
            case Character.INITIAL_QUOTE_PUNCTUATION:
            case Character.FINAL_QUOTE_PUNCTUATION:
            case Character.OTHER_PUNCTUATION:
                return true;
            default:
                return false;
        }
    }

    static boolean space(int code) {
        return code == '\t' || code == '\n' || Character.getType(code) == Character.SPACE_SEPARATOR;
    }

    static String titled(String text) {
        StringBuilder out = new StringBuilder();
        boolean first = true;
        for (int i = 0; i < text.length(); ) {
            int code = text.codePointAt(i);
            out.appendCodePoint(first ? Character.toTitleCase(code) : code);
            first = space(code);
            i += Character.charCount(code);
        }
        return out.toString();
    }

    public static void main(String[] args) {
        String text = "a B1 _-(\u201cx\u201d)+$\u20ac^~\u00a0\u00ab\u00bb\u00bd\u2014\u2026\u2192\u3002\u0301";
        StringBuilder kinds = new StringBuilder();
        int marks = 0;
        for (int i = 0; i < text.length(); i++) {
            kinds.append(Character.getType(text.charAt(i))).append(' ');
            if (punctuation(text.charAt(i))) {
                marks++;
            }
        }
        System.out.println(kinds.toString().trim());
        System.out.println(marks + " " + space(' ') + space('x') + " " + Character.isTitleCase((int) 'A'));
        System.out.println(titled("the \u01c6 of\u00a0many  things"));
    }
}
