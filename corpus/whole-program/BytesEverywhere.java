import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.HashSet;
import java.util.Set;
import java.util.TreeMap;

/** Bytes from texts that are shown, compared, sorted, shifted and counted with their sign and without. */
public class BytesEverywhere {
    static int checksum(byte[] all) {
        int h = 17;
        for (byte b : all) {
            h = h * 31 + (b & 0xff);
        }
        return h;
    }

    static int spread(byte[] all) {
        int low = Integer.MAX_VALUE;
        int high = Integer.MIN_VALUE;
        for (byte b : all) {
            low = Math.min(low, b);
            high = Math.max(high, b);
        }
        return high - low;
    }

    static String kind(byte b) {
        switch (b) {
            case 'a':
                return "a";
            case -61:
                return "first of two";
            default:
                return b > 0 ? "small" : "large";
        }
    }

    static class Frame {
        final byte[] data;
        byte check;

        Frame(byte[] data) {
            this.data = data;
            for (byte b : data) {
                check ^= b;
            }
        }

        boolean fits() {
            byte all = check;
            for (byte b : data) {
                all ^= b;
            }
            return all == 0;
        }
    }

    public static void main(String[] args) throws IOException {
        byte[] data = "aé-ü~".getBytes(StandardCharsets.UTF_8);
        System.out.println(checksum(data) + " " + spread(data) + " " + Arrays.hashCode(data));
        for (byte b : data) {
            System.out.print(kind(b) + ":" + b + ":" + (b >> 2) + ":" + (b >>> 28) + ":" + (int) (char) b + ":" + (b & 0x7f) + " ");
        }
        System.out.println();
        byte[] sorted = data.clone();
        Arrays.sort(sorted);
        System.out.println(Arrays.toString(sorted) + Byte.compare(sorted[0], sorted[1]) + (sorted[0] < sorted[sorted.length - 1]));
        byte up = data[1];
        for (int i = 0; i < 70; i++) {
            up++;
        }
        up += 200;
        System.out.println(up + " " + (up & 0xff) + " " + Integer.toHexString(up) + " " + String.format("%02x", data[1]));
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        out.write(data);
        out.write(300);
        byte[] whole = out.toByteArray();
        ByteArrayInputStream in = new ByteArrayInputStream(whole);
        int next;
        int sum = 0;
        while ((next = in.read()) != -1) {
            sum += next;
        }
        System.out.println(sum + " " + whole.length + " " + whole[whole.length - 1]);
        Set<Byte> seen = new HashSet<>();
        TreeMap<Byte, Integer> counts = new TreeMap<>();
        for (byte b : data) {
            seen.add(b);
            counts.merge(b, 1, Integer::sum);
        }
        System.out.println(seen.size() + " " + counts.firstKey() + " " + counts);
        Frame frame = new Frame(data);
        System.out.println(frame.check + " " + frame.fits());
        long wide = 0;
        for (int i = 0; i < 4; i++) {
            wide = wide << 8 | data[i] & 0xffL;
        }
        System.out.println(wide + " " + (data[1] * 2) + " " + (double) data[1] + " " + -data[1] + " " + ~data[1]);
        System.out.println(Arrays.equals(data, sorted) + " " + (data[1] == sorted[0]) + " " + (data[1] == (byte) 0xc3) + " " + (data[1] == 0xc3));
    }
}
