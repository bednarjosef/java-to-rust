package library.java.util;

import java.util.Arrays;
import java.util.stream.IntStream;

/** A set of small numbers, one bit for each. */
public class BitSet {
    private long[] words;

    public BitSet() {
        this(64);
    }

    public BitSet(int size) {
        if (size < 0) {
            throw new NegativeArraySizeException("nbits < 0: " + size);
        }
        words = new long[(size + 63) / 64];
    }

    /** The set of the bits that are set in the numbers, 64 of each. */
    public static BitSet valueOf(long[] words) {
        int count = words.length;
        while (count > 0 && words[count - 1] == 0) {
            count--;
        }
        BitSet set = new BitSet(0);
        set.words = Arrays.copyOf(words, count);
        return set;
    }

    /** The same for bytes, the lowest first. */
    public static BitSet valueOf(byte[] bytes) {
        long[] words = new long[(bytes.length + 7) / 8];
        for (int i = 0; i < bytes.length; i++) {
            words[i / 8] |= (bytes[i] & 0xffL) << (i % 8 * 8);
        }
        return valueOf(words);
    }

    private static void check(int i) {
        if (i < 0) {
            throw new IndexOutOfBoundsException("bitIndex < 0: " + i);
        }
    }

    private static void check(int from, int to) {
        if (from < 0) {
            throw new IndexOutOfBoundsException("fromIndex < 0: " + from);
        }
        if (to < 0) {
            throw new IndexOutOfBoundsException("toIndex < 0: " + to);
        }
        if (from > to) {
            throw new IndexOutOfBoundsException("fromIndex: " + from + " > toIndex: " + to);
        }
    }

    private void reach(int count) {
        if (count > words.length) {
            words = Arrays.copyOf(words, Math.max(2 * words.length, count));
        }
    }

    public boolean get(int i) {
        check(i);
        return i / 64 < words.length && (words[i / 64] >>> (i % 64) & 1) != 0;
    }

    public void set(int i) {
        check(i);
        reach(i / 64 + 1);
        words[i / 64] |= 1L << (i % 64);
    }

    public void set(int i, boolean value) {
        if (value) {
            set(i);
        } else {
            clear(i);
        }
    }

    public void set(int from, int to, boolean value) {
        if (value) {
            set(from, to);
        } else {
            clear(from, to);
        }
    }

    public void set(int from, int to) {
        check(from, to);
        for (int i = from; i < to; i++) {
            set(i);
        }
    }

    public void clear(int i) {
        check(i);
        if (i / 64 < words.length) {
            words[i / 64] &= ~(1L << (i % 64));
        }
    }

    public void clear(int from, int to) {
        check(from, to);
        int end = Math.min(to, words.length * 64);
        for (int i = from; i < end; i++) {
            clear(i);
        }
    }

    public void clear() {
        Arrays.fill(words, 0);
    }

    public void flip(int i) {
        check(i);
        reach(i / 64 + 1);
        words[i / 64] ^= 1L << (i % 64);
    }

    public void flip(int from, int to) {
        check(from, to);
        for (int i = from; i < to; i++) {
            flip(i);
        }
    }

    public int nextSetBit(int from) {
        if (from < 0) {
            throw new IndexOutOfBoundsException("fromIndex < 0: " + from);
        }
        int w = from / 64;
        if (w >= words.length) {
            return -1;
        }
        long word = words[w] & (-1L << (from % 64));
        while (word == 0) {
            w++;
            if (w == words.length) {
                return -1;
            }
            word = words[w];
        }
        return w * 64 + Long.numberOfTrailingZeros(word);
    }

    public int nextClearBit(int from) {
        if (from < 0) {
            throw new IndexOutOfBoundsException("fromIndex < 0: " + from);
        }
        int i = from;
        while (get(i)) {
            i++;
        }
        return i;
    }

    public int previousSetBit(int from) {
        int i = Math.min(from, words.length * 64 - 1);
        while (i >= 0 && !get(i)) {
            i--;
        }
        return i;
    }

    public int cardinality() {
        int count = 0;
        for (long word : words) {
            count += Long.bitCount(word);
        }
        return count;
    }

    /** One more than the greatest number in the set. */
    public int length() {
        for (int w = words.length - 1; w >= 0; w--) {
            if (words[w] != 0) {
                return w * 64 + 64 - Long.numberOfLeadingZeros(words[w]);
            }
        }
        return 0;
    }

    /** For how many numbers there is room. */
    public int size() {
        return words.length * 64;
    }

    public long[] toLongArray() {
        return Arrays.copyOf(words, (length() + 63) / 64);
    }

    public byte[] toByteArray() {
        byte[] bytes = new byte[(length() + 7) / 8];
        for (int i = 0; i < bytes.length; i++) {
            bytes[i] = (byte) (words[i / 8] >>> (i % 8 * 8));
        }
        return bytes;
    }

    /** The numbers in the set, the least first. */
    public IntStream stream() {
        return IntStream.range(0, words.length * 64).filter(i -> get(i));
    }

    public Object clone() {
        BitSet copy = new BitSet(0);
        copy.words = Arrays.copyOf(words, words.length);
        return copy;
    }

    public boolean isEmpty() {
        return length() == 0;
    }

    public void and(BitSet other) {
        for (int w = 0; w < words.length; w++) {
            words[w] &= w < other.words.length ? other.words[w] : 0;
        }
    }

    public void or(BitSet other) {
        reach(other.words.length);
        for (int w = 0; w < other.words.length; w++) {
            words[w] |= other.words[w];
        }
    }

    public void xor(BitSet other) {
        reach(other.words.length);
        for (int w = 0; w < other.words.length; w++) {
            words[w] ^= other.words[w];
        }
    }

    public void andNot(BitSet other) {
        for (int w = 0; w < Math.min(words.length, other.words.length); w++) {
            words[w] &= ~other.words[w];
        }
    }

    public boolean intersects(BitSet other) {
        for (int w = 0; w < Math.min(words.length, other.words.length); w++) {
            if ((words[w] & other.words[w]) != 0) {
                return true;
            }
        }
        return false;
    }

    @Override
    public boolean equals(Object o) {
        if (!(o instanceof BitSet other)) {
            return false;
        }
        for (int w = 0; w < Math.max(words.length, other.words.length); w++) {
            if ((w < words.length ? words[w] : 0) != (w < other.words.length ? other.words[w] : 0)) {
                return false;
            }
        }
        return true;
    }

    @Override
    public int hashCode() {
        long hash = 1234;
        for (int w = words.length - 1; w >= 0; w--) {
            hash ^= words[w] * (w + 1);
        }
        return (int) (hash >> 32 ^ hash);
    }

    @Override
    public String toString() {
        StringBuilder text = new StringBuilder("{");
        for (int i = nextSetBit(0); i >= 0; i = nextSetBit(i + 1)) {
            if (text.length() > 1) {
                text.append(", ");
            }
            text.append(i);
        }
        return text.append("}").toString();
    }
}
