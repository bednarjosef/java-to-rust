package library.java.nio;

import java.nio.InvalidMarkException;

/** A part of an array: from a place that moves as it is read or filled, up to a limit. */
public abstract class Buffer {
    /** Where the buffer begins in its array. */
    final int start;
    private final int capacity;
    private int limit;
    private int position;
    private int mark = -1;

    Buffer(int start, int capacity, int position, int limit) {
        this.start = start;
        this.capacity = capacity;
        this.position = position;
        this.limit = limit;
    }

    public final int capacity() {
        return capacity;
    }

    public final int position() {
        return position;
    }

    public final int limit() {
        return limit;
    }

    public final int remaining() {
        return limit - position;
    }

    public final boolean hasRemaining() {
        return position < limit;
    }

    public final int arrayOffset() {
        return start;
    }

    public final boolean hasArray() {
        return true;
    }

    public final boolean isReadOnly() {
        return false;
    }

    public Buffer position(int place) {
        if (place < 0 || place > limit) {
            throw new IllegalArgumentException("newPosition " + (place < 0 ? "< 0: (" + place + " < 0)" : "> limit: (" + place + " > " + limit + ")"));
        }
        position = place;
        if (mark > position) {
            mark = -1;
        }
        return this;
    }

    public Buffer limit(int end) {
        if (end < 0 || end > capacity) {
            throw new IllegalArgumentException("newLimit " + (end < 0 ? "< 0: (" + end + " < 0)" : "> capacity: (" + end + " > " + capacity + ")"));
        }
        limit = end;
        position = Math.min(position, limit);
        if (mark > limit) {
            mark = -1;
        }
        return this;
    }

    public Buffer mark() {
        mark = position;
        return this;
    }

    public Buffer reset() {
        if (mark < 0) {
            throw new InvalidMarkException();
        }
        position = mark;
        return this;
    }

    public Buffer clear() {
        position = 0;
        limit = capacity;
        mark = -1;
        return this;
    }

    public Buffer flip() {
        limit = position;
        position = 0;
        mark = -1;
        return this;
    }

    public Buffer rewind() {
        position = 0;
        mark = -1;
        return this;
    }

    /** The place in the array where the next {@code count} go, or -1 if so many are not left. */
    final int next(int count) {
        if (count > limit - position) {
            return -1;
        }
        int at = start + position;
        position += count;
        return at;
    }

    /** The place in the array of the {@code count} that begin at {@code index}. */
    final int at(int index, int count) {
        if (index < 0 || count > limit - index) {
            throw new IndexOutOfBoundsException();
        }
        return start + index;
    }

    static void inside(int start, int count, int length) {
        if (start < 0 || count < 0 || count > length - start) {
            throw new IndexOutOfBoundsException("Range [" + start + ", " + start + " + " + count + ") out of bounds for length " + length);
        }
    }
}
