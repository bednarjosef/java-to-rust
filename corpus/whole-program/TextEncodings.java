import java.nio.charset.Charset;
import java.nio.charset.StandardCharsets;
import java.util.List;

/** Texts as bytes in several encodings, and back. */
public class TextEncodings {
    static String shown(byte[] bytes) {
        StringBuilder out = new StringBuilder();
        for (byte b : bytes) {
            out.append(Character.forDigit(b >> 4 & 15, 16)).append(Character.forDigit(b & 15, 16));
        }
        return out.toString();
    }

    static class Reader {
        private final byte[] input;
        private final Charset encoding;

        Reader(byte[] input, Charset encoding) {
            this.input = input;
            this.encoding = encoding == null ? StandardCharsets.UTF_8 : encoding;
        }

        String read() {
            return new String(input, encoding);
        }
    }

    public static void main(String[] args) {
        String text = "na\u00efve \u20ac5";
        List<Charset> all = List.of(StandardCharsets.UTF_8, StandardCharsets.ISO_8859_1, StandardCharsets.UTF_16BE,
                StandardCharsets.UTF_16LE, StandardCharsets.UTF_16);
        for (Charset c : all) {
            byte[] bytes = text.getBytes(c);
            System.out.println(shown(bytes) + " " + bytes.length);
            System.out.println(new Reader(bytes, c).read().equals(text));
        }
        System.out.println(new Reader(text.getBytes(StandardCharsets.UTF_8), null).read());
        System.out.println(shown("ab".getBytes(Charset.forName("UTF-16"))));
        System.out.println(shown("ab".getBytes(StandardCharsets.UTF_16LE)));
    }
}
