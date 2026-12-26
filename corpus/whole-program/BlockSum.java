/** A checksum that works on blocks, and keeps what does not fill one until more comes. */
public class BlockSum {
    interface Sum {
        void update(byte[] b, int off, int len);
        long value();
    }

    static class Lanes implements Sum {
        static final int BLOCK = 8;
        static final int FIRST = -1540483477;
        static final int SECOND = -1028477387;
        private final byte[] one = new byte[1];
        private final int[] lanes = new int[2];
        private final byte[] rest = new byte[BLOCK];
        private final int seed;
        private int total;
        private int pos;
        private boolean mixed;

        Lanes() { this(0); }

        Lanes(int seed) {
            this.seed = seed;
            start();
        }

        private void start() {
            lanes[0] = seed + FIRST + SECOND;
            lanes[1] = seed - FIRST;
        }

        void update(int b) {
            one[0] = (byte) (b & 0xff);
            update(one, 0, 1);
        }

        @Override public void update(byte[] b, int off, int len) {
            if (len <= 0) return;
            total += len;
            int end = off + len;
            if (pos + len - BLOCK < 0) {
                System.arraycopy(b, off, rest, pos, len);
                pos += len;
                return;
            }
            if (pos > 0) {
                int size = BLOCK - pos;
                System.arraycopy(b, off, rest, pos, size);
                mix(rest, 0);
                off += size;
            }
            while (off <= end - BLOCK) {
                mix(b, off);
                off += BLOCK;
            }
            pos = end - off;
            if (pos > 0) System.arraycopy(b, off, rest, 0, pos);
        }

        private void mix(byte[] b, int at) {
            int a = lanes[0];
            int c = lanes[1];
            for (int i = 0; i < BLOCK; i += 2) {
                a = Integer.rotateLeft(a + (b[at + i] & 0xff) * SECOND, 13) * FIRST;
                c = Integer.rotateLeft(c ^ (b[at + i + 1] & 0xff) * FIRST, 7) + a;
            }
            lanes[0] = a;
            lanes[1] = c;
            mixed = true;
        }

        void reset() {
            start();
            total = 0;
            pos = 0;
            mixed = false;
        }

        @Override public long value() {
            int hash = mixed ? lanes[0] ^ Integer.rotateLeft(lanes[1], 5) : lanes[1] + SECOND;
            hash += total;
            for (int i = 0; i < pos; i++) hash = (hash ^ (rest[i] & 0xff)) * FIRST;
            hash ^= hash >>> 15;
            return hash & 0xffffffffL;
        }
    }

    public static void main(String[] args) {
        Lanes sum = new Lanes();
        for (String s : new String[] {"", "a", "abcdefgh", "a text that is longer than a block"}) {
            sum.reset();
            byte[] all = s.getBytes();
            sum.update(all, 0, all.length);
            System.out.println(s.length() + " " + Long.toHexString(sum.value()));
            sum.reset();
            for (int i = 0; i < all.length; i += 3) sum.update(all, i, Math.min(3, all.length - i));
            sum.update('!');
            System.out.println(Long.toHexString(sum.value()));
        }
    }
}
