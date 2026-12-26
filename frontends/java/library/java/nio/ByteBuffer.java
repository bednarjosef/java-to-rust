package library.java.nio;

import java.nio.BufferOverflowException;
import java.nio.BufferUnderflowException;

/** Bytes in a part of an array, and numbers made of several of them. */
public final class ByteBuffer extends Buffer implements Comparable<ByteBuffer> {
    private final byte[] all;
    private boolean smallFirst;

    private ByteBuffer(byte[] all, int start, int capacity, int position, int limit) {
        super(start, capacity, position, limit);
        this.all = all;
    }

    public static ByteBuffer allocate(int capacity) {
        if (capacity < 0) {
            throw new IllegalArgumentException("capacity < 0: (" + capacity + " < 0)");
        }
        return new ByteBuffer(new byte[capacity], 0, capacity, 0, capacity);
    }

    public static ByteBuffer allocateDirect(int capacity) {
        return allocate(capacity);
    }

    public static ByteBuffer wrap(byte[] all) {
        return new ByteBuffer(all, 0, all.length, 0, all.length);
    }

    public static ByteBuffer wrap(byte[] all, int start, int count) {
        inside(start, count, all.length);
        return new ByteBuffer(all, 0, all.length, start, start + count);
    }

    public byte[] array() {
        return all;
    }

    public ByteOrder order() {
        return smallFirst ? ByteOrder.LITTLE_ENDIAN : ByteOrder.BIG_ENDIAN;
    }

    public ByteBuffer order(ByteOrder order) {
        smallFirst = order == ByteOrder.LITTLE_ENDIAN;
        return this;
    }

    public ByteBuffer slice() {
        return new ByteBuffer(all, start + position(), remaining(), 0, remaining());
    }

    public ByteBuffer slice(int from, int count) {
        inside(from, count, limit());
        return new ByteBuffer(all, start + from, count, 0, count);
    }

    public ByteBuffer duplicate() {
        return new ByteBuffer(all, start, capacity(), position(), limit());
    }

    public ByteBuffer asReadOnlyBuffer() {
        return duplicate();
    }

    public ByteBuffer compact() {
        int left = remaining();
        System.arraycopy(all, start + position(), all, start, left);
        clear();
        position(left);
        return this;
    }

    public byte get() {
        return all[taken(1)];
    }

    public byte get(int index) {
        return all[at(index, 1)];
    }

    public ByteBuffer get(byte[] into) {
        return get(into, 0, into.length);
    }

    public ByteBuffer get(byte[] into, int from, int count) {
        inside(from, count, into.length);
        System.arraycopy(all, taken(count), into, from, count);
        return this;
    }

    public ByteBuffer put(byte b) {
        all[given(1)] = b;
        return this;
    }

    public ByteBuffer put(int index, byte b) {
        all[at(index, 1)] = b;
        return this;
    }

    public ByteBuffer put(byte[] from) {
        return put(from, 0, from.length);
    }

    public ByteBuffer put(byte[] from, int first, int count) {
        inside(first, count, from.length);
        System.arraycopy(from, first, all, given(count), count);
        return this;
    }

    public ByteBuffer put(ByteBuffer from) {
        int count = from.remaining();
        int to = given(count);
        System.arraycopy(from.all, from.taken(count), all, to, count);
        return this;
    }

    public short getShort() {
        return (short) number(taken(2), 2);
    }

    public short getShort(int index) {
        return (short) number(at(index, 2), 2);
    }

    public ByteBuffer putShort(short value) {
        return set(given(2), 2, value);
    }

    public ByteBuffer putShort(int index, short value) {
        return set(at(index, 2), 2, value);
    }

    public char getChar() {
        return (char) number(taken(2), 2);
    }

    public char getChar(int index) {
        return (char) number(at(index, 2), 2);
    }

    public ByteBuffer putChar(char value) {
        return set(given(2), 2, value);
    }

    public ByteBuffer putChar(int index, char value) {
        return set(at(index, 2), 2, value);
    }

    public int getInt() {
        return (int) number(taken(4), 4);
    }

    public int getInt(int index) {
        return (int) number(at(index, 4), 4);
    }

    public ByteBuffer putInt(int value) {
        return set(given(4), 4, value);
    }

    public ByteBuffer putInt(int index, int value) {
        return set(at(index, 4), 4, value);
    }

    public long getLong() {
        return number(taken(8), 8);
    }

    public long getLong(int index) {
        return number(at(index, 8), 8);
    }

    public ByteBuffer putLong(long value) {
        return set(given(8), 8, value);
    }

    public ByteBuffer putLong(int index, long value) {
        return set(at(index, 8), 8, value);
    }

    public float getFloat() {
        return Float.intBitsToFloat((int) number(taken(4), 4));
    }

    public float getFloat(int index) {
        return Float.intBitsToFloat((int) number(at(index, 4), 4));
    }

    public ByteBuffer putFloat(float value) {
        return set(given(4), 4, Float.floatToIntBits(value));
    }

    public ByteBuffer putFloat(int index, float value) {
        return set(at(index, 4), 4, Float.floatToIntBits(value));
    }

    public double getDouble() {
        return Double.longBitsToDouble(number(taken(8), 8));
    }

    public double getDouble(int index) {
        return Double.longBitsToDouble(number(at(index, 8), 8));
    }

    public ByteBuffer putDouble(double value) {
        return set(given(8), 8, Double.doubleToLongBits(value));
    }

    public ByteBuffer putDouble(int index, double value) {
        return set(at(index, 8), 8, Double.doubleToLongBits(value));
    }

    private int taken(int count) {
        int at = next(count);
        if (at < 0) {
            throw new BufferUnderflowException();
        }
        return at;
    }

    private int given(int count) {
        int at = next(count);
        if (at < 0) {
            throw new BufferOverflowException();
        }
        return at;
    }

    private long number(int at, int count) {
        long value = 0;
        for (int i = 0; i < count; i++) {
            value = value << 8 | all[smallFirst ? at + count - 1 - i : at + i] & 0xff;
        }
        return value;
    }

    private ByteBuffer set(int at, int count, long value) {
        for (int i = 0; i < count; i++) {
            all[smallFirst ? at + i : at + count - 1 - i] = (byte) (value >> 8 * i);
        }
        return this;
    }

    @Override
    public ByteBuffer position(int place) {
        super.position(place);
        return this;
    }

    @Override
    public ByteBuffer limit(int end) {
        super.limit(end);
        return this;
    }

    @Override
    public ByteBuffer mark() {
        super.mark();
        return this;
    }

    @Override
    public ByteBuffer reset() {
        super.reset();
        return this;
    }

    @Override
    public ByteBuffer clear() {
        super.clear();
        return this;
    }

    @Override
    public ByteBuffer flip() {
        super.flip();
        return this;
    }

    @Override
    public ByteBuffer rewind() {
        super.rewind();
        return this;
    }

    @Override
    public int compareTo(ByteBuffer other) {
        for (int i = 0; i < remaining() && i < other.remaining(); i++) {
            int order = Byte.compare(get(position() + i), other.get(other.position() + i));
            if (order != 0) {
                return order;
            }
        }
        return Integer.compare(remaining(), other.remaining());
    }

    @Override
    public boolean equals(Object other) {
        return other instanceof ByteBuffer that && remaining() == that.remaining() && compareTo(that) == 0;
    }

    @Override
    public int hashCode() {
        int code = 1;
        for (int i = limit() - 1; i >= position(); i--) {
            code = 31 * code + get(i);
        }
        return code;
    }

    @Override
    public String toString() {
        return "java.nio.HeapByteBuffer[pos=" + position() + " lim=" + limit() + " cap=" + capacity() + "]";
    }
}
