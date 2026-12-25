package library.java.io;

import java.io.Closeable;
import java.io.IOException;

/** What characters are read from. */
public abstract class Reader implements Closeable {
    /** Reads up to {@code count} characters, and says how many, or -1 at the end. */
    public abstract int read(char[] into, int start, int count) throws IOException;

    @Override
    public abstract void close() throws IOException;

    public int read() throws IOException {
        char[] one = new char[1];
        return read(one, 0, 1) == -1 ? -1 : one[0];
    }

    public int read(char[] into) throws IOException {
        return read(into, 0, into.length);
    }

    public long skip(long count) throws IOException {
        long done = 0;
        while (done < count && read() != -1) {
            done++;
        }
        return done;
    }

    public boolean ready() throws IOException {
        return false;
    }
}
