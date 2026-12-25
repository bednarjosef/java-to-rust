package library.java.io;

/** What is written, as a text. */
public class StringWriter extends Writer {
    private final StringBuffer text = new StringBuffer();

    public StringWriter() {}

    public StringWriter(int size) {}

    @Override
    public void write(char[] from, int start, int count) {
        text.append(from, start, count);
    }

    @Override
    public void write(int c) {
        text.append((char) c);
    }

    @Override
    public void write(String more) {
        text.append(more);
    }

    @Override
    public void write(String more, int start, int count) {
        text.append(more.substring(start, start + count));
    }

    @Override
    public StringWriter append(CharSequence more) {
        text.append(more);
        return this;
    }

    @Override
    public StringWriter append(char c) {
        text.append(c);
        return this;
    }

    @Override
    public void flush() {}

    @Override
    public void close() {}

    public StringBuffer getBuffer() {
        return text;
    }

    @Override
    public String toString() {
        return text.toString();
    }
}
