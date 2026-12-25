package library.java.io;

/** Reads the bytes of an array. */
public class ByteArrayInputStream extends InputStream {
    private final byte[] bytes;
    private final int end;
    private int at;

    public ByteArrayInputStream(byte[] bytes) {
        this(bytes, 0, bytes.length);
    }

    public ByteArrayInputStream(byte[] bytes, int start, int count) {
        this.bytes = bytes;
        this.at = start;
        this.end = Math.min(start + count, bytes.length);
    }

    @Override
    public int read() {
        return at < end ? bytes[at++] & 0xff : -1;
    }

    @Override
    public int available() {
        return end - at;
    }

    @Override
    public void close() {}
}
