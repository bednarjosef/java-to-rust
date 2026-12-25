import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.stream.Collectors;

/** Patterns: whether a text has one, what its parts are, and what is put in its place. */
public class PatternsOfText {
    private static final Pattern NUMBER = Pattern.compile("-?\\d+(\\.\\d+)?");
    private static final Pattern VARIABLE = Pattern.compile("\\$\\{(\\w+)\\}");
    private static final Pattern PAIR = Pattern.compile("(\\w+)\\s*=\\s*(\\d+)(;.*)?");

    private final Pattern words;
    private int hits;

    PatternsOfText(String words) {
        this.words = Pattern.compile("(" + words + ")s?");
    }

    int count(String text) {
        Matcher m = words.matcher(text);
        int n = 0;
        while (m.find()) {
            n++;
            hits++;
        }
        return n;
    }

    static boolean isNumber(String s) {
        return s != null && NUMBER.matcher(s).matches();
    }

    static double sum(String text) {
        double all = 0;
        Matcher m = NUMBER.matcher(text);
        while (m.find()) {
            all += Double.parseDouble(m.group());
        }
        return all;
    }

    static int read(String line) {
        Matcher m = PAIR.matcher(line);
        if (!m.matches()) {
            return -1;
        }
        String name = m.group(1);
        int n = Integer.parseInt(m.group(2));
        if (m.group(3) != null) {
            n += m.group(3).length();
        }
        return name.length() * 100 + n;
    }

    static String fill(String template, Map<String, String> values) {
        Matcher m = VARIABLE.matcher(template);
        StringBuilder sb = new StringBuilder();
        while (m.find()) {
            String value = values.getOrDefault(m.group(1), "?");
            m.appendReplacement(sb, Matcher.quoteReplacement(value));
        }
        m.appendTail(sb);
        return sb.toString();
    }

    record Token(String kind, String text) {}

    static List<Token> tokens(String code) {
        Pattern p = Pattern.compile("\\s*(?:(\\d+)|([a-z]+)|([-+*/()]))");
        List<Token> all = new ArrayList<>();
        Matcher m = p.matcher(code);
        while (m.find()) {
            if (m.group(1) != null) {
                all.add(new Token("number", m.group(1)));
            } else if (m.group(2) != null) {
                all.add(new Token("name", m.group(2)));
            } else {
                all.add(new Token("sign", m.group(3)));
            }
        }
        return all;
    }

    static String kind(String s) {
        if (s.matches("[A-Z][a-z]*")) {
            return "word";
        }
        if (s.matches("(\\d{1,3}\\.){3}\\d{1,3}")) {
            return "address";
        }
        return Pattern.matches("[^@ ]+@[\\w-.]+", s) ? "mail" : "other";
    }

    static String clean(String s) {
        return s.trim().replaceAll("[^a-z0-9]+", "-").replaceAll("^-|-$", "").replaceFirst("(\\w+)-(\\w+)", "$2_$1");
    }

    static String first(String text) {
        Matcher m = Pattern.compile("[aeiou]{2,}", Pattern.CASE_INSENSITIVE).matcher(text);
        return m.find() ? m.group() + "@" + m.start() + "-" + m.end() : "none";
    }

    static String date(String text) {
        Matcher m = Pattern.compile("(?<year>\\d{4})-(?<month>\\d\\d)").matcher(text);
        if (m.find()) {
            return m.group("month") + "/" + m.group("year") + " at " + m.start("month") + " of " + m.groupCount();
        }
        m = Pattern.compile("(\\d+)/(\\d+)").matcher(text);
        if (m.lookingAt()) {
            return m.group(1) + "/" + m.group(2);
        }
        return "never";
    }

    public static void main(String[] args) {
        PatternsOfText animals = new PatternsOfText(args.length > 0 ? args[0] : "cat|dog");
        System.out.println(animals.count("cats and dogs and a cat") + " " + animals.hits);
        System.out.println(isNumber("12") + " " + isNumber("1.") + " " + isNumber(null) + " " + sum("1 and -2.5 and 4"));
        System.out.println(read("abc = 12") + " " + read("x=5; more") + " " + read("x5"));
        System.out.println(fill("Dear ${name}, you owe ${sum}$ to ${who}.", Map.of("name", "Ann", "sum", "$5")));
        for (Token t : tokens("12 + (ab*3) - c")) {
            System.out.println(t.kind() + ": " + t.text() + " " + t);
        }
        for (String s : new String[] {"Hello", "10.0.0.1", "a-b@example.com", "a b", ""}) {
            System.out.println(kind(s));
        }
        System.out.println(clean(" --hello, big world!! ") + " " + first("bad Eager") + " " + first("xyz"));
        System.out.println(date("on 2024-05 it") + ", " + date("12/24 x") + ", " + date("on 12/24"));
        List<String> tags = Pattern.compile("#(\\w+)").matcher("a #one two #three").results()
                .map(r -> r.group(1)).collect(Collectors.toList());
        List<String> long_ = Pattern.compile("\\w{4,}").matcher("a long word or two of them").results()
                .map(r -> r.group()).collect(Collectors.toList());
        System.out.println(tags + " " + long_);
        System.out.println(Arrays.toString("x, y;z ,,w,,".split("\\s*[,;]\\s*")) + " " + "2024-01-05T10".split("[-T]", 2)[1]);
        Pattern spaces = Pattern.compile("\\s+");
        for (String w : spaces.split("to be or  not ")) {
            System.out.print(w + "|");
        }
        System.out.println();
        String wide = "caf\u00e9 12 \u0663";
        System.out.println(wide.replaceAll("(\\w+)", "<$1>") + " " + wide.replaceAll("[\\d\\s]+", "_"));
    }
}
