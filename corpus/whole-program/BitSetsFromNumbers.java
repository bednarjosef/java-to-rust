import java.util.Arrays;
import java.util.BitSet;

/** Sets of bits that are made of numbers, and numbers that are made of them. */
public class BitSetsFromNumbers {
    /** How many bits two sets of a size have in common. */
    static class Filter {
        private final BitSet bits;

        Filter(int size) {
            bits = new BitSet(size);
        }

        void add(String word) {
            for (int seed = 3; seed < 8; seed += 2) {
                int hash = seed;
                for (char c : word.toCharArray()) {
                    hash = hash * 31 * seed + c;
                }
                bits.set(Math.abs(hash % bits.size()));
            }
        }

        boolean has(Filter other) {
            BitSet common = (BitSet) other.bits.clone();
            common.and(bits);
            return common.equals(other.bits);
        }
    }

    public static void main(String[] args) {
        BitSet key = BitSet.valueOf(new long[] {0x4E2F_1375_6D51_BE35L, 5, 0});
        System.out.println(key.cardinality() + " " + key.length() + " " + key.size() + " " + key.previousSetBit(64));
        System.out.println(Arrays.toString(key.toLongArray()));
        BitSet text = BitSet.valueOf("bits".getBytes());
        System.out.println(text + " " + new String(text.toByteArray()));
        text.set(4, 9, false);
        text.set(30, 32, true);
        System.out.println(text + " " + text.length());
        Filter all = new Filter(100);
        for (String word : new String[] {"one", "two", "three"}) {
            all.add(word);
        }
        Filter two = new Filter(100);
        two.add("two");
        System.out.println(all.has(two) + " " + two.has(all));
        two.add("four");
        System.out.println(all.has(two) + " " + all.bits.size());
    }
}
