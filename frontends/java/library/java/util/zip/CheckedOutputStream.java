package library.java.util.zip;

import java.io.IOException;
import library.java.io.FilterOutputStream;
import library.java.io.OutputStream;

/** Bytes that are summed up as they are written. */
public class CheckedOutputStream extends FilterOutputStream {
    private final Checksum sum;

    public CheckedOutputStream(OutputStream out, Checksum sum) {
        super(out);
        this.sum = sum;
    }

    @Override
    public void write(int b) throws IOException {
        out.write(b);
        sum.update(b);
    }

    @Override
    public void write(byte[] bytes, int from, int count) throws IOException {
        out.write(bytes, from, count);
        sum.update(bytes, from, count);
    }

    public Checksum getChecksum() {
        return sum;
    }
}
