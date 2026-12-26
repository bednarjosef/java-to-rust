package library.java.nio;

import java.nio.BufferOverflowException;
import java.nio.BufferUnderflowException;

/** Characters in a part of an array. */
public final class CharBuffer extends Buffer implements Comparable<CharBuffer>, CharSequence {
    private final char[] all;

    private CharBuffer(char[] all, int start, int capacity, int position, int limit) {
        super(start, capacity, position, limit);
        this.all = all;
    }

    public static CharBuffer allocate(int capacity) {
        if (capacity < 0) {
            throw new IllegalArgumentException("capacity < 0: (" + capacity + " < 0)");
        }
        return new CharBuffer(new char[capacity], 0, capacity, 0, capacity);
    }

    public static CharBuffer wrap(char[] all) {
        return new CharBuffer(all, 0, all.length, 0, all.length);
    }

    public static CharBuffer wrap(char[] all, int start, int count) {
        inside(start, count, all.length);
        return new CharBuffer(all, 0, all.length, start, start + count);
    }

    public static CharBuffer wrap(CharSequence text) {
        return wrap(text.toString().toCharArray());
    }

    public static CharBuffer wrap(CharSequence text, int from, int to) {
        inside(from, to - from, text.length());
        return wrap(text.toString().toCharArray(), from, to - from);
    }

    public char[] array() {
        return all;
    }

    public CharBuffer slice() {
        return new CharBuffer(all, start + position(), remaining(), 0, remaining());
    }

    public CharBuffer duplicate() {
        return new CharBuffer(all, start, capacity(), position(), limit());
    }

    public CharBuffer asReadOnlyBuffer() {
        return duplicate();
    }

    public CharBuffer compact() {
        int left = remaining();
        System.arraycopy(all, start + position(), all, start, left);
        clear();
        position(left);
        return this;
    }

    public char get() {
        int at = next(1);
        if (at < 0) {
            throw new BufferUnderflowException();
        }
        return all[at];
    }

    public char get(int index) {
        return all[at(index, 1)];
    }

    public CharBuffer get(char[] into) {
        return get(into, 0, into.length);
    }

    public CharBuffer get(char[] into, int from, int count) {
        inside(from, count, into.length);
        int at = next(count);
        if (at < 0) {
            throw new BufferUnderflowException();
        }
        System.arraycopy(all, at, into, from, count);
        return this;
    }

    public CharBuffer put(char c) {
        int at = next(1);
        if (at < 0) {
            throw new BufferOverflowException();
        }
        all[at] = c;
        return this;
    }

    public CharBuffer put(int index, char c) {
        all[at(index, 1)] = c;
        return this;
    }

    public CharBuffer put(char[] from) {
        return put(from, 0, from.length);
    }

    public CharBuffer put(char[] from, int first, int count) {
        inside(first, count, from.length);
        int at = next(count);
        if (at < 0) {
            throw new BufferOverflowException();
        }
        System.arraycopy(from, first, all, at, count);
        return this;
    }

    public CharBuffer put(CharBuffer from) {
        int count = from.remaining();
        if (count > remaining()) {
            throw new BufferOverflowException();
        }
        System.arraycopy(from.all, from.next(count), all, next(count), count);
        return this;
    }

    public CharBuffer put(String from) {
        return put(from.toCharArray());
    }

    public CharBuffer append(char c) {
        return put(c);
    }

    public CharBuffer append(CharSequence text) {
        return put(String.valueOf(text));
    }

    @Override
    public int length() {
        return remaining();
    }

    @Override
    public char charAt(int index) {
        return all[at(position() + index, 1)];
    }

    @Override
    public CharBuffer subSequence(int from, int to) {
        inside(from, to - from, remaining());
        return new CharBuffer(all, start, capacity(), position() + from, position() + to);
    }

    @Override
    public CharBuffer position(int place) {
        super.position(place);
        return this;
    }

    @Override
    public CharBuffer limit(int end) {
        super.limit(end);
        return this;
    }

    @Override
    public CharBuffer mark() {
        super.mark();
        return this;
    }

    @Override
    public CharBuffer reset() {
        super.reset();
        return this;
    }

    @Override
    public CharBuffer clear() {
        super.clear();
        return this;
    }

    @Override
    public CharBuffer flip() {
        super.flip();
        return this;
    }

    @Override
    public CharBuffer rewind() {
        super.rewind();
        return this;
    }

    @Override
    public int compareTo(CharBuffer other) {
        return toString().compareTo(other.toString());
    }

    @Override
    public boolean equals(Object other) {
        return other instanceof CharBuffer that && toString().equals(that.toString());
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
        return new String(all, start + position(), remaining());
    }
}
