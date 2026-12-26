package library.java.lang;

/** Methods of {@code java.lang.StringBuilder}. */
public final class StringBuilderMethods {
    private StringBuilderMethods() {}

    public static StringBuilder repeat(StringBuilder text, CharSequence part, int count) {
        for (int i = 0; i < count; i++) {
            text.append(part);
        }
        return text;
    }

    public static StringBuilder repeat(StringBuilder text, int c, int count) {
        for (int i = 0; i < count; i++) {
            text.append((char) c);
        }
        return text;
    }

    public static StringBuilder insert(StringBuilder text, int at, CharSequence part, int from, int to) {
        return text.insert(at, part.subSequence(from, to).toString());
    }

    public static int indexOf(StringBuilder text, String part, int from) {
        return text.toString().indexOf(part, from);
    }

    public static int lastIndexOf(StringBuilder text, String part, int from) {
        return text.toString().lastIndexOf(part, from);
    }

    public static int codePointAt(StringBuilder text, int at) {
        return text.charAt(at);
    }

    public static int codePointBefore(StringBuilder text, int at) {
        return text.charAt(at - 1);
    }

    public static int codePointCount(StringBuilder text, int from, int to) {
        return text.substring(from, to).length();
    }

    public static int offsetByCodePoints(StringBuilder text, int at, int count) {
        return StringMethods.offsetByCodePoints(text.toString(), at, count);
    }
}
