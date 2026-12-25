package library.java.io;

import java.io.Closeable;
import java.io.IOException;
import java.util.ArrayList;
import java.util.List;

/** What bytes are read from. */
public abstract class InputStream implements Closeable {
    /** The next byte, from 0 to 255, or -1 at the end. */
    public abstract int read() throws IOException;

    public int read(byte[] into, int start, int count) throws IOException {
        int found = 0;
        while (found < count) {
            int next = read();
            if (next == -1) {
                return found == 0 ? -1 : found;
            }
            into[start + found] = (byte) next;
            found++;
        }
        return found;
    }

    public int read(byte[] into) throws IOException {
        return read(into, 0, into.length);
    }

    public byte[] readAllBytes() throws IOException {
        List<Byte> all = new ArrayList<>();
        for (int next = read(); next != -1; next = read()) {
            all.add((byte) next);
        }
        byte[] out = new byte[all.size()];
        for (int i = 0; i < out.length; i++) {
            out[i] = all.get(i);
        }
        return out;
    }

    public long skip(long count) throws IOException {
        long done = 0;
        while (done < count && read() != -1) {
            done++;
        }
        return done;
    }

    public int available() throws IOException {
        return 0;
    }

    @Override
    public void close() throws IOException {}
}
