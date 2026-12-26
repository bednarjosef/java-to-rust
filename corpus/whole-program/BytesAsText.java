import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.Base64;

/** Bytes that become text and come back: in base 64, as characters of one byte, and in parts. */
public class BytesAsText {
    /** The code points of a text, and texts made of some of them. */
    private static String middle(String text) {
        int[] points = text.codePoints().toArray();
        int skip = points.length / 4;
        return new String(points, skip, points.length - 2 * skip);
    }

    /** What stands at the end of each row is moved beside what stands at the start. */
    private static byte[] close(byte[] row, int kept, byte[] added) {
        byte[] out = Arrays.copyOf(row, row.length);
        System.arraycopy(added, 0, out, out.length - added.length, added.length);
        Arrays.fill(out, kept, out.length - added.length, (byte) '.');
        return out;
    }

    private static int distance(int reach) {
        int sum = 0;
        for (int dy = -4; dy <= 4; dy++) {
            for (int dx = -4; dx <= 4; dx++) {
                int far = Math.max(Math.abs(dx), Math.abs(dy));
                if (far <= reach) {
                    sum += far;
                }
            }
        }
        return sum;
    }

    public static void main(String[] args) {
        Base64.Encoder encoder = Base64.getEncoder();
        for (String s : new String[] {"", "f", "fo", "foo", "foob", "a longer text?>"}) {
            byte[] bytes = s.getBytes(StandardCharsets.UTF_8);
            String code = encoder.encodeToString(bytes);
            String short_ = Base64.getUrlEncoder().withoutPadding().encodeToString(bytes);
            System.out.println(code + " " + short_ + " " + new String(Base64.getDecoder().decode(code), StandardCharsets.UTF_8));
        }
        try {
            Base64.getDecoder().decode("ab*c");
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
        byte[] latin = "caf\u00e9".getBytes(StandardCharsets.ISO_8859_1);
        System.out.println(latin.length + " " + latin[3] + " " + new String(latin, StandardCharsets.ISO_8859_1));
        System.out.println(middle("one or two words"));
        byte[] row = close("abcdefgh".getBytes(StandardCharsets.UTF_8), 3, "xy".getBytes(StandardCharsets.UTF_8));
        System.out.println(new String(row, StandardCharsets.UTF_8) + " " + new String(row, 2, 5, StandardCharsets.UTF_8));
        System.out.println(distance(2) + " " + distance(9));
        try {
            int n = Integer.parseInt(args.length == 0 ? "x" : "3");
            System.out.println("-".repeat(n + 1));
        } catch (IllegalArgumentException e) {
            System.out.println("no number " + "=".repeat(5));
        }
    }
}
