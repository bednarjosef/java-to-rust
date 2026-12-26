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

    public static boolean isTitleCase(int code) {
        return code <= 0xffff && isTitleCase((char) code);
    }

    public static int toTitleCase(int code) {
        return code <= 0xffff ? toTitleCase((char) code) : Character.toUpperCase(code);
    }

    /** The kinds of the characters from ' ' on that are no letters or digits, and what is among them. */
    private static final String PLAIN = " !\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~";
    private static final int[] KINDS = {
        12, 24, 24, 24, 26, 24, 24, 24, 21, 22, 24, 25, 24, 20, 24, 24, 24, 24, 25, 25, 25, 24, 24, 21, 24, 22, 27, 23, 27, 21, 25, 22, 25
    };

    public static int getType(char c) {
        return getType((int) c);
    }

    /** What kind of character it is, by the number that Java has for the kind. Only rare ones are not told apart. */
    public static int getType(int code) {
        if (Character.isDigit(code)) {
            return Character.DECIMAL_DIGIT_NUMBER;
        }
        if (Character.isLetter(code)) {
            return code == 0xaa || code == 0xba ? Character.OTHER_LETTER : isTitleCase(code) ? Character.TITLECASE_LETTER
                    : Character.isUpperCase(code) ? Character.UPPERCASE_LETTER : Character.isLowerCase(code) ? Character.LOWERCASE_LETTER
                    : Character.OTHER_LETTER;
        }
        if (code < 0x7f) {
            return code < ' ' ? Character.CONTROL : KINDS[PLAIN.indexOf(code)];
        }
        return code < 0x100 ? latin(code) : code >= 0x2000 && code < 0x2070 ? punctuation(code) : other(code);
    }

    private static int latin(int code) {
        return switch (code) {
            case 0xa0 -> Character.SPACE_SEPARATOR;
            case 0xa1, 0xa7, 0xb6, 0xb7, 0xbf -> Character.OTHER_PUNCTUATION;
            case 0xa2, 0xa3, 0xa4, 0xa5 -> Character.CURRENCY_SYMBOL;
            case 0xa8, 0xaf, 0xb4, 0xb8 -> Character.MODIFIER_SYMBOL;
            case 0xab -> Character.INITIAL_QUOTE_PUNCTUATION;
            case 0xbb -> Character.FINAL_QUOTE_PUNCTUATION;
            case 0xac, 0xb1, 0xd7, 0xf7 -> Character.MATH_SYMBOL;
            case 0xad -> Character.FORMAT;
            case 0xb2, 0xb3, 0xb9, 0xbc, 0xbd, 0xbe -> Character.OTHER_NUMBER;
            case 0xa6, 0xa9, 0xae, 0xb0 -> Character.OTHER_SYMBOL;
            default -> Character.CONTROL;
        };
    }

    private static int punctuation(int code) {
        if (code <= 0x200a || code == 0x202f || code == 0x205f) {
            return Character.SPACE_SEPARATOR;
        }
        if (code <= 0x200f || code >= 0x202a && code <= 0x202e || code >= 0x2060) {
            return Character.FORMAT;
        }
        if (code <= 0x2015) {
            return Character.DASH_PUNCTUATION;
        }
        return switch (code) {
            case 0x2018, 0x201b, 0x201c, 0x201f, 0x2039 -> Character.INITIAL_QUOTE_PUNCTUATION;
            case 0x2019, 0x201d, 0x203a -> Character.FINAL_QUOTE_PUNCTUATION;
            case 0x201a, 0x201e, 0x2045 -> Character.START_PUNCTUATION;
            case 0x2046 -> Character.END_PUNCTUATION;
            case 0x2028 -> Character.LINE_SEPARATOR;
            case 0x2029 -> Character.PARAGRAPH_SEPARATOR;
            case 0x203f, 0x2040, 0x2054 -> Character.CONNECTOR_PUNCTUATION;
            case 0x2044, 0x2052 -> Character.MATH_SYMBOL;
            default -> Character.OTHER_PUNCTUATION;
        };
    }

    private static int other(int code) {
        if (code == 0x1680 || code == 0x3000) {
            return Character.SPACE_SEPARATOR;
        }
        if (code >= 0xd800 && code < 0xf900) {
            return code < 0xe000 ? Character.SURROGATE : Character.PRIVATE_USE;
        }
        if (code < 0x370 && code >= 0x300 || code >= 0x20d0 && code < 0x2100 || code >= 0xfe00 && code < 0xfe10 || code >= 0xfe20 && code < 0xfe30) {
            return Character.NON_SPACING_MARK;
        }
        if (code >= 0x20a0 && code < 0x20d0) {
            return Character.CURRENCY_SYMBOL;
        }
        if (code < 0x20a0 && code >= 0x2070 || code >= 0x2150 && code < 0x2190 || code >= 0x2460 && code < 0x249c) {
            return Character.OTHER_NUMBER;
        }
        if (code >= 0x2190 && code < 0x2195 || code >= 0x2200 && code < 0x2300 || code >= 0x27c0 && code < 0x2800 || code >= 0x2900 && code < 0x2b00) {
            return Character.MATH_SYMBOL;
        }
        if (code >= 0x3008 && code <= 0x3011 || code >= 0x3014 && code <= 0x301b) {
            return code % 2 == 0 ? Character.START_PUNCTUATION : Character.END_PUNCTUATION;
        }
        if (code >= 0x3001 && code < 0x3004 || code >= 0x5be && code < 0x700 || code >= 0xfe10 && code < 0xff21) {
            return Character.OTHER_PUNCTUATION;
        }
        return code >= 0x2100 && code < 0x3400 || code >= 0x1f000 && code < 0x1fb00 ? Character.OTHER_SYMBOL : Character.UNASSIGNED;
    }
}
