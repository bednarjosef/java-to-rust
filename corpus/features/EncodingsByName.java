import java.nio.charset.Charset;
import java.nio.charset.StandardCharsets;

public class EncodingsByName {
    static class Source {
        private final String text;
        private final Charset charset;

        Source(String text, Charset charset) {
            this.text = text;
            this.charset = charset == null ? StandardCharsets.UTF_8 : charset;
        }

        int bytes() {
            return text.getBytes(charset).length;
        }

        String again() {
            return new String(text.getBytes(charset), charset);
        }
    }

    public static void main(String[] args) {
        Source a = new Source("na\u00efve \u20ac5", null);
        Source b = new Source("plain", StandardCharsets.UTF_8);
        System.out.println(a.bytes() + " " + a.again() + " " + a.charset);
        System.out.println(b.bytes() + " " + b.again() + " " + b.charset.name());
        System.out.println(a.charset.equals(b.charset));
    }
}
