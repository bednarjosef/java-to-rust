package library.java.io;

/** Reads a text. */
public class StringReader extends Reader {
    private final String text;
    private int at;

    public StringReader(String text) {
        this.text = text;
    }

    @Override
    public int read() {
        return at < text.length() ? text.charAt(at++) : -1;
    }

    @Override
    public int read(char[] into, int start, int count) {
        if (count == 0) {
            return 0;
        }
        if (at >= text.length()) {
            return -1;
        }
        int found = Math.min(count, text.length() - at);
        for (int i = 0; i < found; i++) {
            into[start + i] = text.charAt(at + i);
        }
        at += found;
        return found;
    }

    @Override
    public boolean ready() {
        return true;
    }

    @Override
    public void close() {}
}
