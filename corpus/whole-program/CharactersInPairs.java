/** Code that is ready for characters of two halves, given texts that have none. */
public class CharactersInPairs {
    static int bytesOf(String text) {
        int bytes = 0;
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            if (Character.isHighSurrogate(c) && i + 1 < text.length() && Character.isLowSurrogate(text.charAt(i + 1))) {
                bytes += 4;
                i++;
            } else if (Character.isSurrogate(c)) {
                bytes++;
            } else {
                bytes += c < 0x80 ? 1 : c < 0x800 ? 2 : 3;
            }
        }
        return bytes;
    }

    static int spaces(CharSequence text) {
        int count = 0;
        int i = 0;
        while (i < text.length()) {
            int point = Character.codePointAt(text, i);
            if (Character.isWhitespace(point)) {
                count++;
            }
            i += Character.charCount(point);
        }
        return count;
    }

    static boolean splits(String text, int at) {
        return Character.isSurrogatePair(text.charAt(at - 1), text.charAt(at));
    }

    public static void main(String[] args) {
        System.out.println(bytesOf("plain") + " " + bytesOf("h\u00e9llo \u20ac5"));
        System.out.println(spaces("a b  c") + " " + splits("abc", 1));
    }
}
