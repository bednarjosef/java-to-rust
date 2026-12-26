package library.java.nio;

import java.nio.BufferOverflowException;
import java.nio.BufferUnderflowException;

/** Bytes with a place in them where the next ones are written or read. */
public class ByteBuffer {
    private final byte[] bytes;
    private final int start;
    private final int capacity;
    private int limit;
    private int at;
    private int mark = -1;
    private boolean little;

    private ByteBuffer(byte[] bytes, int start, int capacity) {
        this.bytes = bytes;
        this.start = start;
        this.capacity = capacity;
        this.limit = capacity;
    }

    public static ByteBuffer allocate(int size) {
        return new ByteBuffer(new byte[size], 0, size);
    }

    public static ByteBuffer allocateDirect(int size) {
        return allocate(size);
    }

    public static ByteBuffer wrap(byte[] bytes) {
        return new ByteBuffer(bytes, 0, bytes.length);
    }

    public static ByteBuffer wrap(byte[] bytes, int from, int count) {
        ByteBuffer out = wrap(bytes);
        out.at = from;
        out.limit = from + count;
        return out;
    }

    public ByteOrder order() {
        return little ? ByteOrder.LITTLE_ENDIAN : ByteOrder.BIG_ENDIAN;
    }

    public ByteBuffer order(ByteOrder order) {
        little = order == ByteOrder.LITTLE_ENDIAN;
        return this;
    }

    public int capacity() {
        return capacity;
    }

    public int limit() {
        return limit;
    }

    public ByteBuffer limit(int limit) {
        if (limit < 0 || limit > capacity) {
            throw new IllegalArgumentException("newLimit > capacity: (" + limit + " > " + capacity + ")");
        }
        this.limit = limit;
        at = Math.min(at, limit);
        return this;
    }

    public int position() {
        return at;
    }

    public ByteBuffer position(int position) {
        if (position < 0 || position > limit) {
            throw new IllegalArgumentException("newPosition > limit: (" + position + " > " + limit + ")");
        }
        at = position;
        return this;
    }

    public int remaining() {
        return limit - at;
    }

    public boolean hasRemaining() {
        return at < limit;
    }

    public boolean hasArray() {
        return true;
    }

    public byte[] array() {
        return bytes;
    }

    public int arrayOffset() {
        return start;
    }

    public ByteBuffer clear() {
        at = 0;
        limit = capacity;
        mark = -1;
        return this;
    }

    public ByteBuffer flip() {
        limit = at;
        at = 0;
        mark = -1;
        return this;
    }

    public ByteBuffer rewind() {
        at = 0;
        mark = -1;
        return this;
    }

    public ByteBuffer mark() {
        mark = at;
        return this;
    }

    public ByteBuffer reset() {
        at = mark;
        return this;
    }

    public ByteBuffer compact() {
        int left = remaining();
        System.arraycopy(bytes, start + at, bytes, start, left);
        clear();
        at = left;
        return this;
    }

    public ByteBuffer slice() {
        return new ByteBuffer(bytes, start + at, remaining());
    }

    public ByteBuffer duplicate() {
        ByteBuffer out = new ByteBuffer(bytes, start, capacity);
        out.limit = limit;
        out.at = at;
        out.mark = mark;
        return out;
    }

    /** Where the next {@code size} bytes to read are, which are read then. */
    private int next(int size) {
        if (size > limit - at) {
            throw new BufferUnderflowException();
        }
        at += size;
        return at - size;
    }

    /** Where the next {@code size} bytes to write go. */
    private int room(int size) {
        if (size > limit - at) {
            throw new BufferOverflowException();
        }
        at += size;
        return at - size;
    }

    private long number(int index, int size) {
        if (index < 0 || size > limit - index) {
            throw new IndexOutOfBoundsException();
        }
        long number = 0;
        for (int i = 0; i < size; i++) {
            number = number << 8 | bytes[start + index + (little ? size - 1 - i : i)] & 0xff;
        }
        return number;
    }

    private ByteBuffer write(int index, int size, long number) {
        if (index < 0 || size > limit - index) {
            throw new IndexOutOfBoundsException();
        }
        for (int i = 0; i < size; i++) {
            bytes[start + index + (little ? i : size - 1 - i)] = (byte) (number >> 8 * i);
        }
        return this;
    }

    public byte get() {
        return bytes[start + next(1)];
    }

    public byte get(int index) {
        return (byte) number(index, 1);
    }

    public ByteBuffer get(byte[] to) {
        return get(to, 0, to.length);
    }

    public ByteBuffer get(byte[] to, int from, int count) {
        System.arraycopy(bytes, start + next(count), to, from, count);
        return this;
    }

    public ByteBuffer put(byte b) {
        bytes[start + room(1)] = b;
        return this;
    }

    public ByteBuffer put(int index, byte b) {
        return write(index, 1, b);
    }

    public ByteBuffer put(byte[] from) {
        return put(from, 0, from.length);
    }

    public ByteBuffer put(byte[] from, int first, int count) {
        System.arraycopy(from, first, bytes, start + room(count), count);
        return this;
    }

    public ByteBuffer put(ByteBuffer from) {
        int count = from.remaining();
        System.arraycopy(from.bytes, from.start + from.next(count), bytes, start + room(count), count);
        return this;
    }

    public short getShort() {
        return (short) number(next(2), 2);
    }

    public short getShort(int index) {
        return (short) number(index, 2);
    }

    public ByteBuffer putShort(short number) {
        return write(room(2), 2, number);
    }

    public ByteBuffer putShort(int index, short number) {
        return write(index, 2, number);
    }

    public char getChar() {
        return (char) number(next(2), 2);
    }

    public char getChar(int index) {
        return (char) number(index, 2);
    }

    public ByteBuffer putChar(char c) {
        return write(room(2), 2, c);
    }

    public int getInt() {
        return (int) number(next(4), 4);
    }

    public int getInt(int index) {
        return (int) number(index, 4);
    }

    public ByteBuffer putInt(int number) {
        return write(room(4), 4, number);
    }

    public ByteBuffer putInt(int index, int number) {
        return write(index, 4, number);
    }

    public long getLong() {
        return number(next(8), 8);
    }

    public long getLong(int index) {
        return number(index, 8);
    }

    public ByteBuffer putLong(long number) {
        return write(room(8), 8, number);
    }

    public ByteBuffer putLong(int index, long number) {
        return write(index, 8, number);
    }

    public float getFloat() {
        return Float.intBitsToFloat(getInt());
    }

    public float getFloat(int index) {
        return Float.intBitsToFloat(getInt(index));
    }

    public ByteBuffer putFloat(float number) {
        return putInt(Float.floatToIntBits(number));
    }

    public double getDouble() {
        return Double.longBitsToDouble(getLong());
    }

    public double getDouble(int index) {
        return Double.longBitsToDouble(getLong(index));
    }

    public ByteBuffer putDouble(double number) {
        return putLong(Double.doubleToLongBits(number));
    }
}
