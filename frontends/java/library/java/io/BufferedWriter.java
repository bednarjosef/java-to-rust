package library.java.io;

import java.io.IOException;

/** Hands on what is written, which costs nothing here. */
public class BufferedWriter extends Writer {
    private final Writer to;

    public BufferedWriter(Writer to) {
        this.to = to;
    }

    public BufferedWriter(Writer to, int size) {
        this(to);
    }

    @Override
    public void write(char[] from, int start, int count) throws IOException {
        to.write(from, start, count);
    }

    @Override
    public void write(int c) throws IOException {
        to.write(c);
    }

    @Override
    public void write(String text) throws IOException {
        to.write(text);
    }

    public void newLine() throws IOException {
        to.write("\n");
    }

    @Override
    public void flush() throws IOException {
        to.flush();
    }

    @Override
    public void close() throws IOException {
        to.close();
    }
}
