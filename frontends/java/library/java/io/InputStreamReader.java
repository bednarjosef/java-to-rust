package library.java.io;

import java.io.IOException;
import java.nio.charset.Charset;

/** Reads the characters that the bytes of a stream stand for. */
public class InputStreamReader extends Reader {
    private final InputStream from;

    public InputStreamReader(InputStream from) {
        this.from = from;
    }

    public InputStreamReader(InputStream from, String charset) {
        this(from);
    }

    public InputStreamReader(InputStream from, Charset charset) {
        this(from);
    }

    @Override
    public int read() throws IOException {
        int first = from.read();
        if (first < 0xc0) {
            return first;
        }
        int more = first < 0xe0 ? 1 : first < 0xf0 ? 2 : 3;
        int c = first & (0x3f >> more);
        for (int i = 0; i < more; i++) {
            c = c << 6 | from.read() & 0x3f;
        }
        return c;
    }

    @Override
    public int read(char[] into, int start, int count) throws IOException {
        int found = 0;
        while (found < count) {
            int next = read();
            if (next == -1) {
                return found == 0 ? -1 : found;
            }
            into[start + found] = (char) next;
            found++;
        }
        return found;
    }

    @Override
    public boolean ready() throws IOException {
        return from.available() > 0;
    }

    @Override
    public void close() throws IOException {
        from.close();
    }
}
