package library.java.util.zip;

import java.io.IOException;
import library.java.io.FilterInputStream;
import library.java.io.InputStream;

/** Bytes that are summed up as they are read. */
public class CheckedInputStream extends FilterInputStream {
    private final Checksum sum;

    public CheckedInputStream(InputStream in, Checksum sum) {
        super(in);
        this.sum = sum;
    }

    @Override
    public int read() throws IOException {
        int next = in.read();
        if (next != -1) {
            sum.update(next);
        }
        return next;
    }

    @Override
    public int read(byte[] into, int start, int count) throws IOException {
        int found = in.read(into, start, count);
        if (found > 0) {
            sum.update(into, start, found);
        }
        return found;
    }

    public Checksum getChecksum() {
        return sum;
    }
}
