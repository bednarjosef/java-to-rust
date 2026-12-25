package library.java.io;

import java.io.Closeable;
import java.io.IOException;

/** What bytes are written to. */
public abstract class OutputStream implements Closeable {
    public abstract void write(int b) throws IOException;

    public void write(byte[] from, int start, int count) throws IOException {
        for (int i = 0; i < count; i++) {
            write(from[start + i]);
        }
    }

    public void write(byte[] all) throws IOException {
        write(all, 0, all.length);
    }

    public void flush() throws IOException {}

    @Override
    public void close() throws IOException {}
}
