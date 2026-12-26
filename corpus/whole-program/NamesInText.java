/** Finds the names in a line, as a scanner of a language does: by what can start one and what can go on. */
public class NamesInText {
    private final String text;
    private int at;

    NamesInText(String text) {
        this.text = text;
    }

    private String next() {
        while (at < text.length() && !Character.isJavaIdentifierStart(text.charAt(at))) {
            at++;
        }
        int from = at;
        while (at < text.length() && Character.isJavaIdentifierPart(text.charAt(at))) {
            at++;
        }
        return text.substring(from, at);
    }

    static boolean isName(String s) {
        int first = s.codePointAt(0);
        if (!Character.isJavaIdentifierStart(first)) {
            return false;
        }
        for (int i = Character.charCount(first); i < s.length();) {
            int c = s.codePointAt(i);
            if (!Character.isJavaIdentifierPart(c)) {
                return false;
            }
            i += Character.charCount(c);
        }
        return true;
    }

    /** What of a text can be put on a line: a pair of halves is one character. */
    static String visible(char[] all) {
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < all.length; i++) {
            char c = all[i];
            int whole = c;
            if (Character.isHighSurrogate(c) && i + 1 < all.length && Character.isLowSurrogate(all[i + 1])) {
                whole = Character.toCodePoint(c, all[++i]);
            }
            if (Character.isIdentifierIgnorable(whole)) {
                out.append('.');
            } else if (Character.isBmpCodePoint(whole)) {
                out.append((char) whole);
            } else {
                out.appendCodePoint(whole);
            }
        }
        return out.toString();
    }

    public static void main(String[] args) {
        NamesInText names = new NamesInText("int total_1 = $sum + 3x * (größe - _y);");
        for (String name = names.next(); !name.isEmpty(); name = names.next()) {
            System.out.println(name);
        }
        for (String s : new String[] {"count", "2nd", "größe", "a-b", "$", "\u00e9t\u00e9"}) {
            System.out.println(s + " " + isName(s));
        }
        System.out.println(visible("one \u0000\u001bend \ud83d\ude00".toCharArray()));
    }
}
