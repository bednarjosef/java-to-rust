package library.java.io;

import java.io.IOException;
import java.io.UTFDataFormatException;

/** Writes numbers and texts as bytes, the highest byte first. */
public class DataOutputStream extends FilterOutputStream {
    protected int written;

    public DataOutputStream(OutputStream out) {
        super(out);
    }

    @Override
    public void write(int b) throws IOException {
        out.write(b);
        written++;
    }

    public void writeBoolean(boolean b) throws IOException {
        write(b ? 1 : 0);
    }

    public void writeByte(int n) throws IOException {
        write(n);
    }

    public void writeShort(int n) throws IOException {
        write(n >>> 8);
        write(n);
    }

    public void writeChar(int c) throws IOException {
        writeShort(c);
    }

    public void writeInt(int n) throws IOException {
        writeShort(n >>> 16);
        writeShort(n);
    }

    public void writeLong(long n) throws IOException {
        writeInt((int) (n >>> 32));
        writeInt((int) n);
    }

    public void writeFloat(float n) throws IOException {
        writeInt(Float.floatToIntBits(n));
    }

    public void writeDouble(double n) throws IOException {
        writeLong(Double.doubleToLongBits(n));
    }

    public void writeBytes(String text) throws IOException {
        for (int i = 0; i < text.length(); i++) {
            write(text.charAt(i));
        }
    }

    public void writeChars(String text) throws IOException {
        for (int i = 0; i < text.length(); i++) {
            writeShort(text.charAt(i));
        }
    }

    /** The length in two bytes, and the text in UTF-8. */
    public void writeUTF(String text) throws IOException {
        byte[] bytes = text.getBytes();
        if (bytes.length > 65535) {
            throw new UTFDataFormatException("encoded string too long: " + bytes.length + " bytes");
        }
        writeShort(bytes.length);
        for (byte b : bytes) {
            write(b);
        }
    }

    public int size() {
        return written;
    }
}
