package library.java.util.zip;

/** The checksum of zip files: the rest of dividing the bytes, as one polynomial, by another. */
public class CRC32 implements Checksum {
    private static final int[] TABLE = table();
    private int rest = -1;

    private static int[] table() {
        int[] table = new int[256];
        for (int i = 0; i < 256; i++) {
            int rest = i;
            for (int bit = 0; bit < 8; bit++) {
                rest = rest >>> 1 ^ ((rest & 1) == 0 ? 0 : 0xedb88320);
            }
            table[i] = rest;
        }
        return table;
    }

    @Override
    public void update(int b) {
        rest = rest >>> 8 ^ TABLE[(rest ^ b) & 0xff];
    }

    @Override
    public void update(byte[] bytes, int from, int count) {
        for (int i = from; i < from + count; i++) {
            update(bytes[i]);
        }
    }

    @Override
    public long getValue() {
        return ~rest & 0xffffffffL;
    }

    @Override
    public void reset() {
        rest = -1;
    }
}
