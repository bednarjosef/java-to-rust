package library.java.io;

import java.io.IOException;
import java.util.ArrayList;
import java.util.List;

/** Keeps the bytes that are written. */
public class ByteArrayOutputStream extends OutputStream {
    private final List<Byte> bytes = new ArrayList<>();

    public ByteArrayOutputStream() {}

    public ByteArrayOutputStream(int size) {}

    @Override
    public void write(int b) {
        bytes.add((byte) b);
    }

    @Override
    public void write(byte[] from, int start, int count) {
        for (int i = 0; i < count; i++) {
            bytes.add(from[start + i]);
        }
    }

    public void writeBytes(byte[] all) {
        write(all, 0, all.length);
    }

    public void writeTo(OutputStream other) throws IOException {
        other.write(toByteArray());
    }

    public byte[] toByteArray() {
        byte[] out = new byte[bytes.size()];
        for (int i = 0; i < out.length; i++) {
            out[i] = bytes.get(i);
        }
        return out;
    }

    public int size() {
        return bytes.size();
    }

    public void reset() {
        bytes.clear();
    }

    @Override
    public void close() {}

    @Override
    public String toString() {
        return new String(toByteArray());
    }
}
