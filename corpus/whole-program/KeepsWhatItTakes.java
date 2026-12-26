import java.util.ArrayList;
import java.util.List;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** Patterns with parts that give nothing back, and halves of characters as numbers. */
public class KeepsWhatItTakes {
    private static final Pattern STEPS = Pattern.compile("^/(?>(?>\\.\\.?/)+)");
    private static final Pattern FIELD = Pattern.compile("(\\w++)\\s*+=\\s*+\"([^\"]*+)\"");
    private static final Pattern VERSION = Pattern.compile("v(\\d++)\\.(\\d{1,3}+)");

    static List<String> fields(String line) {
        List<String> out = new ArrayList<>();
        Matcher m = FIELD.matcher(line);
        while (m.find()) {
            out.add(m.group(1) + " is " + m.group(2));
        }
        return out;
    }

    static boolean stands(int point) {
        return point < Character.MIN_SURROGATE || point > Character.MAX_SURROGATE;
    }

    public static void main(String[] args) {
        for (String path : new String[] {"/../../a/b", "/./x", "/.hidden/x", "/a/../b", "/.././../"}) {
            System.out.println(path + " " + STEPS.matcher(path).replaceFirst("/"));
        }
        System.out.println(fields("name = \"box\" size=\"3 x 4\" empty=\"\" wrong=\"more"));
        for (String text : new String[] {"v1.20", "v12.3456", "v.3", "xv7.1"}) {
            Matcher m = VERSION.matcher(text);
            System.out.println(text + " " + (m.find() ? m.group(1) + "/" + m.group(2) : "none") + " " + VERSION.matcher(text).matches());
        }
        for (int point : new int[] {0x41, 0xD7FF, 0xD800, 0xDC01, 0xDFFF, 0xE000, 0x1F600}) {
            System.out.println(point + " " + stands(point));
        }
    }
}
