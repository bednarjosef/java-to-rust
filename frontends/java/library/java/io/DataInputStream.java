package library.java.io;

import java.io.EOFException;
import java.io.IOException;

/** Reads numbers and texts from bytes, the highest byte first. */
public class DataInputStream extends FilterInputStream {
    public DataInputStream(InputStream in) {
        super(in);
    }

    private int next() throws IOException {
        int b = in.read();
        if (b < 0) {
            throw new EOFException();
        }
        return b;
    }

    public boolean readBoolean() throws IOException {
        return next() != 0;
    }

    public byte readByte() throws IOException {
        return (byte) next();
    }

    public int readUnsignedByte() throws IOException {
        return next();
    }

    public int readUnsignedShort() throws IOException {
        int high = next();
        return high << 8 | next();
    }

    public short readShort() throws IOException {
        return (short) readUnsignedShort();
    }

    public char readChar() throws IOException {
        return (char) readUnsignedShort();
    }

    public int readInt() throws IOException {
        int high = readUnsignedShort();
        return high << 16 | readUnsignedShort();
    }

    public long readLong() throws IOException {
        long high = readInt();
        return high << 32 | readInt() & 0xffffffffL;
    }

    public float readFloat() throws IOException {
        return Float.intBitsToFloat(readInt());
    }

    public double readDouble() throws IOException {
        return Double.longBitsToDouble(readLong());
    }

    public void readFully(byte[] into) throws IOException {
        readFully(into, 0, into.length);
    }

    public void readFully(byte[] into, int start, int count) throws IOException {
        for (int i = 0; i < count; i++) {
            into[start + i] = readByte();
        }
    }

    public int skipBytes(int count) throws IOException {
        return (int) skip(count);
    }

    /** The length in two bytes, and the text in UTF-8. */
    public String readUTF() throws IOException {
        byte[] bytes = new byte[readUnsignedShort()];
        readFully(bytes);
        return new String(bytes);
    }
}
