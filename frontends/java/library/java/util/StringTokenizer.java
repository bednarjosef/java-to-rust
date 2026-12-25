package library.java.util;

import java.util.NoSuchElementException;

/** Takes a text apart at the characters that separate its parts, one part at a time. */
public class StringTokenizer {
    private final String text;
    private final boolean keeps;
    private String separators;
    private int at;

    public StringTokenizer(String text) {
        this(text, " \t\n\r\f", false);
    }

    public StringTokenizer(String text, String separators) {
        this(text, separators, false);
    }

    /** {@code keeps}: a separator is a part of its own. */
    public StringTokenizer(String text, String separators, boolean keeps) {
        this.text = text;
        this.separators = separators;
        this.keeps = keeps;
    }

    private boolean separates(int i) {
        return separators.indexOf(text.charAt(i)) >= 0;
    }

    /** Where the next part starts. */
    private int start(int from) {
        int i = from;
        while (!keeps && i < text.length() && separates(i)) {
            i++;
        }
        return i;
    }

    /** Where the part that starts at {@code from} ends. */
    private int end(int from) {
        int i = from;
        while (i < text.length() && !separates(i)) {
            i++;
        }
        return keeps && i == from && i < text.length() ? i + 1 : i;
    }

    public boolean hasMoreTokens() {
        return start(at) < text.length();
    }

    public String nextToken() {
        int from = start(at);
        if (from >= text.length()) {
            throw new NoSuchElementException();
        }
        at = end(from);
        return text.substring(from, at);
    }

    public String nextToken(String separators) {
        this.separators = separators;
        return nextToken();
    }

    public int countTokens() {
        int count = 0;
        int i = start(at);
        while (i < text.length()) {
            count++;
            i = start(end(i));
        }
        return count;
    }
}
