package library.java.util.zip;

/** The checksum of zlib: two sums of the bytes. */
public class Adler32 implements Checksum {
    private static final int PRIME = 65521;
    private int bytes = 1;
    private int sums;

    @Override
    public void update(int b) {
        bytes = (bytes + (b & 0xff)) % PRIME;
        sums = (sums + bytes) % PRIME;
    }

    @Override
    public void update(byte[] bytes, int from, int count) {
        for (int i = from; i < from + count; i++) {
            update(bytes[i]);
        }
    }

    @Override
    public long getValue() {
        return (long) sums << 16 | bytes;
    }

    @Override
    public void reset() {
        bytes = 1;
        sums = 0;
    }
}
