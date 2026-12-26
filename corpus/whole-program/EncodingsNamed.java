import java.nio.charset.Charset;
import java.nio.charset.StandardCharsets;
import java.nio.charset.UnsupportedCharsetException;

/** Encodings by names that come with the data, and characters that take two letters. */
public class EncodingsNamed {
    static Charset of(String name, Charset otherwise) {
        try {
            return Charset.forName(name);
        } catch (UnsupportedCharsetException e) {
            System.out.println("not known: " + e.getCharsetName());
            return otherwise;
        }
    }

    static String write(int[] codes, Charset to) {
        char[] letters = new char[2];
        StringBuilder out = new StringBuilder();
        for (int code : codes) {
            int many = Character.toChars(code, letters, 0);
            if (many == 1 && to.newEncoder().canEncode(letters[0]) || code > 0xffff && to.equals(StandardCharsets.UTF_8)) {
                out.append(letters, 0, many);
            } else {
                out.append("&#").append(code).append(';');
            }
        }
        return out.toString();
    }

    public static void main(String[] args) {
        int[] codes = {'a', 0xe9, 0x20ac, 0x1f600, 'z'};
        for (String line : "utf8 Latin1 ascii no-such UTF-8".split(" ")) {
            Charset set = of(line, StandardCharsets.US_ASCII);
            System.out.println(line + " is " + set.name() + ": " + write(codes, set));
        }
        System.out.println(Charset.isSupported("big5") + " " + Charset.isSupported("big6"));
    }
}
