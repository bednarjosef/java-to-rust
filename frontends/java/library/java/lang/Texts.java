package library.java.lang;

/** What texts are asked for that few programs need. */
public final class Texts {
    private Texts() {}

    /** The number with so many places. The front end has an operation for it. */
    public static String fixed(double number, int places) {
        return new java.math.BigDecimal(number).setScale(places, java.math.RoundingMode.HALF_EVEN).toPlainString();
    }

    /** The lines without the white space that all of them begin with, and that any of them ends with. */
    public static String stripIndent(String text) {
        if (text.isEmpty()) {
            return text;
        }
        String[] lines = text.replace("\r\n", "\n").replace('\r', '\n').split("\n", -1);
        int least = Integer.MAX_VALUE;
        for (int i = 0; i < lines.length; i++) {
            if (!lines[i].isBlank() || i == lines.length - 1) {
                least = Math.min(least, lines[i].length() - lines[i].stripLeading().length());
            }
        }
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < lines.length; i++) {
            if (i > 0) {
                out.append('\n');
            }
            if (!lines[i].isBlank()) {
                out.append(lines[i].substring(least).stripTrailing());
            }
        }
        return out.toString();
    }

    /** The text with the characters that its escapes stand for. */
    public static String translateEscapes(String text) {
        StringBuilder out = new StringBuilder();
        int length = text.length();
        int i = 0;
        while (i < length) {
            char c = text.charAt(i++);
            if (c != '\\') {
                out.append(c);
                continue;
            }
            char escaped = i < length ? text.charAt(i++) : '\0';
            switch (escaped) {
                case 'b' -> out.append('\b');
                case 'f' -> out.append('\f');
                case 'n' -> out.append('\n');
                case 'r' -> out.append('\r');
                case 's' -> out.append(' ');
                case 't' -> out.append('\t');
                case '\'', '"', '\\' -> out.append(escaped);
                case '0', '1', '2', '3', '4', '5', '6', '7' -> {
                    int end = Math.min(i + (escaped <= '3' ? 2 : 1), length);
                    int code = escaped - '0';
                    while (i < end && text.charAt(i) >= '0' && text.charAt(i) <= '7') {
                        code = code * 8 + (text.charAt(i++) - '0');
                    }
                    out.append((char) code);
                }
                case '\n' -> {
                }
                case '\r' -> {
                    if (i < length && text.charAt(i) == '\n') {
                        i++;
                    }
                }
                default -> throw new IllegalArgumentException(String.format("Invalid escape sequence: \\%c \\\\u%04X", escaped, (int) escaped));
            }
        }
        return out.toString();
    }
}
