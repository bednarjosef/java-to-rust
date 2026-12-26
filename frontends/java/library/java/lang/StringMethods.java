package library.java.lang;

import java.util.List;
import java.util.function.Function;
import java.util.stream.Collectors;

/** Methods of {@code java.lang.String}. */
public final class StringMethods {
    private StringMethods() {}

    public static boolean regionMatches(String text, int from, String other, int start, int length) {
        return regionMatches(text, false, from, other, start, length);
    }

    /** Whether the texts are the same over a length, each from a place of its own. */
    public static boolean regionMatches(String text, boolean ignoreCase, int from, String other, int start, int length) {
        if (from < 0 || start < 0 || from + (long) length > text.length() || start + (long) length > other.length()) {
            return false;
        }
        if (length <= 0) {
            return true;
        }
        String here = text.substring(from, from + length);
        String there = other.substring(start, start + length);
        return ignoreCase ? here.equalsIgnoreCase(there) : here.equals(there);
    }

    public static int indexOf(String text, int c, int from, int to) {
        int at = text.substring(from, to).indexOf(c);
        return at < 0 ? -1 : from + at;
    }

    public static int indexOf(String text, String part, int from, int to) {
        int at = text.substring(from, to).indexOf(part);
        return at < 0 ? -1 : from + at;
    }

    /** The lines, each with more spaces before it, or with fewer where the number is below zero. */
    public static String indent(String text, int n) {
        StringBuilder out = new StringBuilder();
        for (String line : text.lines().toList()) {
            int start = 0;
            while (start < -n && start < line.length() && Character.isWhitespace(line.charAt(start))) {
                start++;
            }
            for (int i = 0; i < n; i++) {
                out.append(' ');
            }
            out.append(line.substring(start)).append('\n');
        }
        return out.toString();
    }

    /** What the text says where it is taken for that of a literal. */
    public static String translateEscapes(String text) {
        StringBuilder out = new StringBuilder();
        int i = 0;
        while (i < text.length()) {
            char c = text.charAt(i++);
            if (c != '\\') {
                out.append(c);
                continue;
            }
            char of = i < text.length() ? text.charAt(i++) : '\0';
            switch (of) {
                case 'b' -> out.append('\b');
                case 'f' -> out.append('\f');
                case 'n' -> out.append('\n');
                case 'r' -> out.append('\r');
                case 's' -> out.append(' ');
                case 't' -> out.append('\t');
                case '\'', '"', '\\' -> out.append(of);
                case '\n' -> {}
                case '\r' -> i += i < text.length() && text.charAt(i) == '\n' ? 1 : 0;
                case '0', '1', '2', '3', '4', '5', '6', '7' -> {
                    int code = of - '0';
                    int end = Math.min(i + (of <= '3' ? 2 : 1), text.length());
                    while (i < end && text.charAt(i) >= '0' && text.charAt(i) <= '7') {
                        code = code * 8 + text.charAt(i++) - '0';
                    }
                    out.append((char) code);
                }
                default -> throw new IllegalArgumentException(String.format("Invalid escape sequence: \\%c \\\\u%04X", of, (int) of));
            }
        }
        return out.toString();
    }

    public static <R> R transform(String text, Function<? super String, ? extends R> f) {
        return f.apply(text);
    }

    public static int codePointCount(String text, int from, int to) {
        return text.substring(from, to).length();
    }
    public static int codePointBefore(String text, int at) {
        return text.charAt(at - 1);
    }

    public static int offsetByCodePoints(String text, int at, int count) {
        int to = at + count;
        if (at < 0 || at > text.length() || to < 0 || to > text.length()) {
            throw new IndexOutOfBoundsException();
        }
        return to;
    }

    /** The lines without the spaces that all of them start with, and without those at their ends. */
    public static String stripIndent(String text) {
        boolean ends = text.endsWith("\n") || text.endsWith("\r");
        List<String> lines = text.lines().toList();
        int least = ends ? 0 : Integer.MAX_VALUE;
        for (int i = 0; i < lines.size(); i++) {
            String line = lines.get(i);
            if (!line.isBlank()) {
                least = Math.min(least, line.length() - line.stripLeading().length());
            } else if (i == lines.size() - 1) {
                least = Math.min(least, line.length());
            }
        }
        int start = least;
        String out = lines.stream().map(line -> line.isBlank() ? "" : line.substring(start).stripTrailing()).collect(Collectors.joining("\n"));
        return ends ? out + "\n" : out;
    }
}
