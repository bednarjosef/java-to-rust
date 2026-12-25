import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.regex.PatternSyntaxException;

/** Patterns that objects, constants and maps keep, and functions that are given what one found. */
public class PatternsInTables {
    enum Kind {
        NUMBER("[0-9]+(\\.[0-9]+)?"), NAME("[a-z]+"), SPACE("\\s+"), SIGN("[-+*/=]|==");

        final Pattern pattern;

        Kind(String regex) {
            pattern = Pattern.compile(regex);
        }
    }

    static final class Rule {
        private final String name;
        private final Pattern pattern;

        Rule(String name, String regex) {
            this.name = name;
            this.pattern = Pattern.compile(regex);
        }

        boolean fits(String s) {
            return pattern.matcher(s).matches();
        }
    }

    static List<String> pieces(String s) {
        List<String> out = new ArrayList<>();
        int at = 0;
        while (at < s.length()) {
            boolean found = false;
            String rest = s.substring(at);
            for (Kind k : Kind.values()) {
                Matcher m = k.pattern.matcher(rest);
                if (m.lookingAt()) {
                    if (k != Kind.SPACE) {
                        out.add(k + ":" + m.group());
                    }
                    at += m.end();
                    found = true;
                    break;
                }
            }
            if (!found) {
                out.add("?" + s.charAt(at));
                at++;
            }
        }
        return out;
    }

    static String show(Matcher m) {
        return m.group(1) + "/" + m.group(2);
    }

    static boolean valid(String regex) {
        try {
            Pattern.compile(regex);
            return true;
        } catch (PatternSyntaxException e) {
            return false;
        }
    }

    static boolean has(String text, String word) {
        return Pattern.compile("\\b" + Pattern.quote(word) + "\\b").matcher(text).find();
    }

    static String upTo(String s, int max) {
        Matcher m = Pattern.compile("\\w+").matcher(s);
        StringBuilder sb = new StringBuilder();
        while (max > 0 && m.find()) {
            sb.append(m.group()).append('.');
            max--;
        }
        return sb.toString();
    }

    static String title(String s) {
        return Pattern.compile("\\b[a-z]").matcher(s).replaceAll(r -> r.group().toUpperCase());
    }

    public static void main(String[] args) {
        System.out.println(pieces("abc 12+x = 4.5!"));
        for (Rule r : List.of(new Rule("a", "a+|b"), new Rule("bc", "[bc]{2}"))) {
            System.out.println(r.name + " " + r.fits("aa") + " " + r.fits("bc") + " " + r.fits("bcb"));
        }
        Matcher m = Pattern.compile("(\\w)-(\\w)").matcher("x a-b");
        if (m.find()) {
            System.out.println(show(m));
        }
        Matcher second = Pattern.compile("(\\d+),(\\d+)").matcher("1,2 30,40");
        while (second.find()) {
            System.out.println(show(second));
        }
        for (String s : new String[] {"(", "a", "[a-"}) {
            System.out.println(valid(s));
        }
        Map<String, Pattern> table = new LinkedHashMap<>();
        table.put("digits", Pattern.compile("\\d+"));
        table.put("letters", Pattern.compile("[a-z]+", Pattern.CASE_INSENSITIVE));
        for (Map.Entry<String, Pattern> e : table.entrySet()) {
            System.out.println(e.getKey() + " " + e.getValue().matcher("AbC").matches() + e.getValue().matcher("a1").find());
        }
        System.out.println(has("a cat.", "cat") + " " + has("cats", "cat") + " " + has("a.b", "."));
        System.out.println(upTo("one two three", 2) + " " + upTo("one", 2) + " " + title("some words"));
        Pattern p = args.length > 0 ? Pattern.compile("x") : Pattern.compile("b+");
        System.out.println(p.matcher("abc").find() + " " + p.pattern() + " " + p);
        System.out.println("Hello World".split(args.length > 0 ? "x" : "o|r").length);
    }
}
