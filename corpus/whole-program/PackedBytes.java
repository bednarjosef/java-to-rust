import java.nio.charset.StandardCharsets;
import java.util.Arrays;

/** Bytes that are numbers from 0 to 255, next to a table of small numbers with a sign. */
public class PackedBytes {
    private static final byte[] LETTERS = {
        'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O', 'P', 'Q', 'R', 'S', 'T', 'U', 'V',
        'W', 'X', 'Y', 'Z', 'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'p', 'q', 'r',
        's', 't', 'u', 'v', 'w', 'x', 'y', 'z', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '+', '/'
    };
    private static final byte[] VALUES = new byte[128];
    private static final byte PAD = '=';

    static {
        Arrays.fill(VALUES, (byte) -1);
        for (int i = 0; i < LETTERS.length; i++) {
            VALUES[LETTERS[i]] = (byte) i;
        }
    }

    /** Writes numbers into bytes, one after the other. */
    static final class Packer {
        private byte[] buffer = new byte[4];
        private int size;

        void put(int value) {
            if (size == buffer.length) {
                buffer = Arrays.copyOf(buffer, size * 2);
            }
            buffer[size++] = (byte) value;
        }

        void putShort(int value) {
            put(value >> 8);
            put(value);
        }

        byte[] done() {
            return Arrays.copyOf(buffer, size);
        }
    }

    static byte[] encode(byte[] data) {
        Packer out = new Packer();
        for (int i = 0; i < data.length; i += 3) {
            int left = data.length - i;
            int bits = (data[i] & 0xff) << 16;
            if (left > 1) {
                bits |= (data[i + 1] & 0xff) << 8;
            }
            if (left > 2) {
                bits |= data[i + 2] & 0xff;
            }
            out.put(LETTERS[bits >> 18 & 63]);
            out.put(LETTERS[bits >> 12 & 63]);
            out.put(left > 1 ? LETTERS[bits >> 6 & 63] : PAD);
            out.put(left > 2 ? LETTERS[bits & 63] : PAD);
        }
        return out.done();
    }

    static byte[] decode(byte[] text) {
        Packer out = new Packer();
        int bits = 0;
        int count = 0;
        for (byte b : text) {
            if (b == PAD) {
                break;
            }
            if (b < 0) {
                continue;
            }
            int value = VALUES[b];
            if (value < 0) {
                continue;
            }
            bits = bits << 6 | value;
            count += 6;
            if (count >= 8) {
                count -= 8;
                out.put(bits >> count);
            }
        }
        return out.done();
    }

    static String hex(byte[] data) {
        StringBuilder out = new StringBuilder();
        for (byte b : data) {
            out.append(Character.forDigit((b >> 4) & 0xf, 16)).append(Character.forDigit(b & 0xf, 16));
        }
        return out.toString();
    }

    static byte[] mixed(byte[] data, byte[] key) {
        byte[] out = data.clone();
        for (int i = 0; i < out.length; i++) {
            out[i] = (byte) (out[i] ^ key[i % key.length]);
        }
        return out;
    }

    static int shortAt(byte[] data, int at) {
        return data[at] << 8 | data[at + 1] & 0xff;
    }

    static int sum(byte[] data) {
        int sum = 0;
        for (byte b : data) {
            sum = (sum << 1 | sum >>> 15) & 0xffff;
            sum = sum + (b & 0xff) & 0xffff;
        }
        return sum;
    }

    public static void main(String[] args) {
        byte[] data = "Grüße, €5!".getBytes(StandardCharsets.UTF_8);
        byte[] coded = encode(data);
        System.out.println(new String(coded, StandardCharsets.UTF_8) + " of " + data.length);
        byte[] back = decode(coded);
        System.out.println(new String(back, StandardCharsets.UTF_8) + " " + Arrays.equals(data, back));
        System.out.println(hex(data) + " " + sum(data));
        byte[] key = {1, (byte) 0x80, 0x7f};
        byte[] secret = mixed(data, key);
        System.out.println(hex(secret) + " " + new String(mixed(secret, key), StandardCharsets.UTF_8));
        Packer numbers = new Packer();
        for (int n : new int[] {1, -2, 300, -32768}) {
            numbers.putShort(n);
        }
        byte[] packed = numbers.done();
        for (int i = 0; i < packed.length; i += 2) {
            System.out.print(shortAt(packed, i) + " ");
        }
        System.out.println();
        int high = 0;
        for (byte b : data) {
            if (b < 0) {
                high++;
            }
        }
        System.out.println(high + " " + Arrays.toString(Arrays.copyOf(data, 4)) + " " + VALUES['z'] + " " + VALUES['!']);
    }
}
