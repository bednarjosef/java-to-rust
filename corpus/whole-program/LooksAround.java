import java.util.ArrayList;
import java.util.List;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** Patterns that look at what stands around a place, and that go back to what a part of them matched. */
public class LooksAround {
    private static final Pattern QUOTED = Pattern.compile("(['\"])(?<text>.*?)\\1");
    private static final Pattern TAG = Pattern.compile("<(?<tag>[a-z]+)>(?<inside>[^<]*)</\\k<tag>>");
    private static final Pattern THOUSANDS = Pattern.compile("(?<=\\d)(?=(\\d{3})+$)");
    private static final Pattern WORD = Pattern.compile("[a-z]++(?!\\()");

    static List<String> quoted(String line) {
        List<String> found = new ArrayList<>();
        Matcher m = QUOTED.matcher(line);
        while (m.find()) {
            found.add(m.group("text"));
        }
        return found;
    }

    static String snake(String name) {
        StringBuilder sb = new StringBuilder();
        for (String part : name.split("(?=[A-Z])")) {
            if (sb.length() > 0) {
                sb.append('_');
            }
            sb.append(part.toLowerCase());
        }
        return sb.toString();
    }

    static String describe(String line) {
        Matcher m = TAG.matcher(line);
        if (!m.find()) {
            return "no tag in " + line;
        }
        return m.group("tag") + " holds [" + m.group("inside") + "]";
    }

    static boolean strong(String password) {
        return password.matches("(?=.*[0-9])(?=.*[a-z])(?=\\S+$).{6,}");
    }

    static int variables(String code) {
        int count = 0;
        Matcher m = WORD.matcher(code);
        while (m.find()) {
            count++;
        }
        return count;
    }

    public static void main(String[] args) {
        System.out.println(quoted("say 'a \"b\"' and \"c\" but not 'd"));
        System.out.println(snake("innerClassName") + " " + snake("HttpServer") + " " + snake("plain"));
        System.out.println(describe("x <b>bold</b> y"));
        System.out.println(describe("x <b>bold</i> y"));
        for (String number : new String[] {"7", "1234", "1234567"}) {
            System.out.println(THOUSANDS.matcher(number).replaceAll(","));
        }
        for (String password : List.of("abc123", "abc", "abcdefg", "ab 1234")) {
            System.out.println(password + " " + strong(password));
        }
        System.out.println(variables("max(a, b) + min(c)"));
        System.out.println("one,two;three".split("[,;]").length);
    }
}
