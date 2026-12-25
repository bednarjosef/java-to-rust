package library.java.io;

import java.io.Closeable;
import java.io.IOException;

/** What characters are written to. */
public abstract class Writer implements Closeable {
    public abstract void write(char[] from, int start, int count) throws IOException;

    public abstract void flush() throws IOException;

    @Override
    public abstract void close() throws IOException;

    public void write(int c) throws IOException {
        write(new char[] {(char) c}, 0, 1);
    }

    public void write(char[] all) throws IOException {
        write(all, 0, all.length);
    }

    public void write(String text) throws IOException {
        write(text.toCharArray(), 0, text.length());
    }

    public void write(String text, int start, int count) throws IOException {
        write(text.substring(start, start + count));
    }

    public Writer append(CharSequence text) throws IOException {
        write(String.valueOf(text));
        return this;
    }

    public Writer append(char c) throws IOException {
        write(c);
        return this;
    }
}
