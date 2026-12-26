/** A separator that nobody ever gives: what is written with it stays behind a test that never holds. */
public class NothingBetweenLines {
    static class Writer {
        private final int length;
        private final byte[] separator;
        private byte[] out = new byte[4];
        private int at;
        private int inLine;

        Writer(int length, byte[] separator) {
            this.length = length;
            if (length > 0) {
                if (separator == null) throw new IllegalArgumentException("a length of " + length + " and no separator");
                byte[] own = separator.clone();
                if (own.length > 2) throw new IllegalArgumentException("a long separator");
                this.separator = own;
            } else {
                this.separator = null;
            }
        }

        private void room(int more) {
            if (at + more > out.length) {
                byte[] larger = new byte[Math.max(out.length * 2, at + more)];
                System.arraycopy(out, 0, larger, 0, at);
                out = larger;
            }
        }

        void write(byte[] input) {
            int start = at;
            for (byte b : input) {
                room(2);
                out[at++] = (byte) (b / 16 + 65);
                out[at++] = (byte) (b % 16 + 65);
            }
            inLine += at - start;
            if (length > 0 && inLine > 0) {
                System.arraycopy(separator, 0, out, at, separator.length);
                at += separator.length;
            }
        }

        String text() {
            return new String(out, 0, at, java.nio.charset.StandardCharsets.US_ASCII);
        }
    }

    public static void main(String[] args) {
        Writer w = new Writer(args.length, null);
        w.write("Hello".getBytes());
        w.write(new byte[] {1, 2, 3});
        System.out.println(w.text() + " " + w.inLine);
    }
}
