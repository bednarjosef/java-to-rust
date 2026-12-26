package library.java.lang;

/** Methods of {@code java.lang.Character}. */
public final class CharacterMethods {
    private CharacterMethods() {}

    public static boolean isValidCodePoint(int code) {
        return code >= 0 && code <= 0x10ffff;
    }

    public static boolean isBmpCodePoint(int code) {
        return code >= 0 && code <= 0xffff;
    }

    public static boolean isSupplementaryCodePoint(int code) {
        return code >= 0x10000 && code <= 0x10ffff;
    }

    public static boolean isISOControl(char c) {
        return c < ' ' || c >= 0x7f && c < 0xa0;
    }

    public static boolean isISOControl(int code) {
        return code >= 0 && code < ' ' || code >= 0x7f && code < 0xa0;
    }

    public static char reverseBytes(char c) {
        return (char) (c << 8 | c >> 8);
    }

    public static char highSurrogate(int code) {
        return (char) ((code - 0x10000 >>> 10) + 0xd800);
    }

    public static char lowSurrogate(int code) {
        return (char) ((code & 0x3ff) + 0xdc00);
    }

    /** The number of a letter that takes two characters. */
    public static int toCodePoint(char high, char low) {
        return 0x10000 + (high - 0xd800 << 10) + low - 0xdc00;
    }

    /** Writes the character into {@code to}. How many places it takes there: one, whichever it is. */
    public static int toChars(int code, char[] to, int at) {
        to[at] = Character.toChars(code)[0];
        return 1;
    }

    public static boolean isJavaIdentifierStart(char c) {
        return Character.isLetter(c) || c == '$' || c == '_' || c >= 0xa2 && c <= 0xa5 || c == 0x203f || c == 0x2040 || c >= 0x20a0 && c <= 0x20c1;
    }

    public static boolean isJavaIdentifierPart(char c) {
        return isJavaIdentifierStart(c) || Character.isDigit(c) || c < 9 || c > 13 && c < 28 || c >= 0x7f && c < 0xa0 || c == 0xad;
    }

    /** Whether the character is two letters of which only the first is a capital. */
    public static boolean isTitleCase(char c) {
        return c == 0x1c5 || c == 0x1c8 || c == 0x1cb || c == 0x1f2 || c >= 0x1f88 && c < 0x1fb0 && c % 16 >= 8 || c == 0x1fbc || c == 0x1fcc || c == 0x1ffc;
    }

    public static char toTitleCase(char c) {
        if (c >= 0x1c4 && c <= 0x1cc) {
            return (char) ((c - 0x1c4) / 3 * 3 + 0x1c5);
        }
        if (c >= 0x1f1 && c <= 0x1f3) {
            return 0x1f2;
        }
        // Georgian has capitals only for words that have no other letters.
        return c >= 0x10d0 && c <= 0x10ff ? c : Character.toUpperCase(c);
    }
}
