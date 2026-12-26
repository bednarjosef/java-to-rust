package library.java.io;

import java.io.IOException;

/** Hands what is written to it on to another. */
public class FilterOutputStream extends OutputStream {
    protected final OutputStream out;

    public FilterOutputStream(OutputStream out) {
        this.out = out;
    }

    @Override
    public void write(int b) throws IOException {
        out.write(b);
    }

    @Override
    public void flush() throws IOException {
        out.flush();
    }

    @Override
    public void close() throws IOException {
        out.close();
    }
}
