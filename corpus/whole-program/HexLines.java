/** Two ways to write bytes, of which one never breaks its lines. */
public class HexLines {
    static final byte[] BREAK = {'\r', '\n'};
    static final byte[] DIGITS = {'0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'a', 'b', 'c', 'd', 'e', 'f'};
    static final byte[] CAPITALS = {'0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'A', 'B', 'C', 'D', 'E', 'F'};

    static abstract class Writer {
        protected final int width;
        protected byte[] out = new byte[256];
        protected int at;
        protected int column;

        Writer(int width) { this.width = width; }

        abstract void write(byte b);

        String text() { return new String(out, 0, at); }
    }

    static class Hex extends Writer {
        private final byte[] ending;
        private final byte[] digits;

        Hex(int width, byte[] ending, byte[] digits) {
            super(width);
            this.digits = digits;
            if (width > 0) {
                this.ending = ending.clone();
            } else {
                this.ending = null;
            }
        }

        @Override void write(byte b) {
            out[at++] = digits[b >> 4 & 15];
            out[at++] = digits[b & 15];
            column += 2;
            if (digits == CAPITALS) out[at++] = ' ';
            if (width > 0 && column >= width) {
                System.arraycopy(ending, 0, out, at, ending.length);
                at += ending.length;
                column = 0;
            }
        }
    }

    static class Bits extends Writer {
        private final byte[] ending;

        Bits(int width) { this(width, null); }

        Bits(int width, byte[] ending) {
            super(width);
            if (width > 0) {
                if (ending == null) throw new IllegalArgumentException("no ending");
                this.ending = ending.clone();
            } else {
                this.ending = null;
            }
        }

        @Override void write(byte b) {
            for (int i = 7; i >= 0; i--) out[at++] = (byte) ('0' + (b >> i & 1));
            column += 8;
            if (width > 0 && column >= width) {
                System.arraycopy(ending, 0, out, at, ending.length);
                at += ending.length;
                column = 0;
            }
        }
    }

    static String all(Writer w, String text) {
        for (byte b : text.getBytes()) w.write(b);
        return w.text();
    }

    public static void main(String[] args) {
        System.out.println(all(new Hex(8, BREAK, DIGITS), "a longer text").replace('\r', '$'));
        System.out.println(all(new Hex(0, null, CAPITALS), "short"));
        System.out.println(all(new Bits(0), "abc"));
    }
}
