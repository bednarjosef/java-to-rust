package library.java.io;

import java.io.IOException;
import java.nio.charset.Charset;

/** Writes characters to a stream of bytes. */
public class OutputStreamWriter extends Writer {
    private final OutputStream to;

    public OutputStreamWriter(OutputStream to) {
        this.to = to;
    }

    public OutputStreamWriter(OutputStream to, String charset) {
        this(to);
    }

    public OutputStreamWriter(OutputStream to, Charset charset) {
        this(to);
    }

    @Override
    public void write(char[] from, int start, int count) throws IOException {
        write(new String(from, start, count));
    }

    @Override
    public void write(int c) throws IOException {
        write(String.valueOf((char) c));
    }

    @Override
    public void write(String text) throws IOException {
        if (to instanceof PrintStream out) {
            out.print(text);
        } else {
            to.write(text.getBytes());
        }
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
