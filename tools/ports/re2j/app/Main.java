package app;

import com.google.re2j.Matcher;
import com.google.re2j.Pattern;
import com.google.re2j.PatternSyntaxException;
import java.util.Arrays;
import java.util.Map;
import java.util.TreeMap;

/** What a user of a regular expression library does with it. */
public class Main {
    private static void find(String regex, int flags, String text) {
        Pattern pattern = Pattern.compile(regex, flags);
        Matcher matcher = pattern.matcher(text);
        System.out.println("/" + pattern.pattern() + "/ flags " + pattern.flags() + " groups " + pattern.groupCount());
        int count = 0;
        while (matcher.find()) {
            StringBuilder line = new StringBuilder();
            line.append("  ").append(matcher.start()).append("..").append(matcher.end()).append(" '")
                .append(matcher.group()).append("'");
            for (int i = 1; i <= matcher.groupCount(); i++) {
                line.append(" ").append(i).append("=").append(matcher.group(i));
            }
            System.out.println(line);
            count++;
        }
        System.out.println("  " + count + " found, matches: " + matcher.reset().matches() + ", looking at: "
            + pattern.matcher(text).lookingAt());
    }

    private static void refuse(String regex) {
        try {
            Pattern.compile(regex);
            System.out.println(regex + " compiles");
        } catch (PatternSyntaxException e) {
            System.out.println(e.getMessage() + " | " + e.getDescription() + " | " + e.getPattern() + " | " + e.getIndex());
        }
    }

    public static void main(String[] args) {
        find("(\\w+)@(\\w+)\\.com", 0, "ann@example.com, bob@test.com; nobody@nowhere.org");
        find("a+b*?c{2,3}", 0, "aabcc abccc accccc bcc");
        find("^(\\d{4})-(\\d{2})-(\\d{2})$", Pattern.MULTILINE, "2024-01-31\nnot a date\n1999-12-24");
        find("hello|help|held", Pattern.CASE_INSENSITIVE, "Hello, HELP me: he held the helm");
        find("x.*y", Pattern.DOTALL, "x1\n2y3y");
        find("(a|ab)(c|bcd)(d*)", 0, "abcd");
        find("(a|ab)(c|bcd)(d*)", Pattern.LONGEST_MATCH, "abcd");
        find("\\p{Lu}\\p{Ll}+|\\p{Greek}+", 0, "Der Fluß heißt Donau, \u03b1\u03b2\u03b3 und \u03a9mega");
        find("[[:alpha:]_][[:alnum:]_]*", 0, "int foo_1 = bar + 42;");
        find("\\bfoo\\b|[^\\s\\w]+", 0, "foo food !? foo...");
        find("(?i)straSSe|\\x{1F600}", 0, "STRASSE strasse \uD83D\uDE00");
        find("", 0, "abc");

        Matcher named = Pattern.compile("(?P<key>[a-z]+)=(?P<value>[^;]*)").matcher("name=Rust;kind=language;");
        while (named.find()) {
            System.out.println(named.group("key") + " -> " + named.group("value") + " at " + named.start("value") + "-" + named.end("value"));
        }
        Map<String, Integer> groups = new TreeMap<>(Pattern.compile("(?P<key>[a-z]+)=(?P<value>[^;]*)").namedGroups());
        System.out.println(groups);

        System.out.println(Pattern.compile("(\\w+) (\\w+)").matcher("one two, three four").replaceAll("$2 $1"));
        System.out.println(Pattern.compile("o").matcher("one two, three four").replaceFirst("0"));
        System.out.println(Pattern.compile("(?P<first>\\w)(\\w*)").matcher("some words here").replaceAll("${first}."));
        System.out.println(Matcher.quoteReplacement("cost: $5 \\ each"));
        System.out.println(Pattern.quote("1+1=2?") + " " + Pattern.matches(Pattern.quote("1+1=2?"), "1+1=2?"));
        StringBuilder out = new StringBuilder();
        Matcher numbers = Pattern.compile("\\d+").matcher("3 apples and 14 pears, 0 plums");
        while (numbers.find()) {
            numbers.appendReplacement(out, String.valueOf(Integer.parseInt(numbers.group()) * 2));
        }
        System.out.println(numbers.appendTail(out));

        System.out.println(Arrays.toString(Pattern.compile("\\s*,\\s*").split("a , b,c ,  d,,")));
        System.out.println(Arrays.toString(Pattern.compile(",").split("a,b,c,d", 2)));
        System.out.println(Arrays.toString(Pattern.compile(",").split("a,b,,", -1)));
        System.out.println(Pattern.matches("[a-c]+", "abcabc") + " " + Pattern.matches("[a-c]+", "abcd"));

        for (String bad : new String[] {"a(b", "a)", "[z-a]", "a**", "*a", "\\8", "(?P<n>a)(?P<n>b)", "a{1001}", "[[:nope:]]", "x{2}{3}", "\\pX"}) {
            refuse(bad);
        }

        // No backtracking: linear where others take forever.
        String as = "a".repeat(2000);
        System.out.println(Pattern.compile("(a*)*b").matcher(as).find() + " " + Pattern.compile("(a?){25}a{25}").matcher("a".repeat(25)).matches());
        System.out.println(Pattern.compile("(x+x+)+y").programSize());
        System.out.println(Pattern.compile("ab|cd").equals(Pattern.compile("ab|cd")) + " " + Pattern.compile("ab|cd").equals(Pattern.compile("ab|cd", Pattern.DOTALL)));
        byte[] utf8 = "caf\u00e9 au lait".getBytes(java.nio.charset.StandardCharsets.UTF_8);
        Matcher bytes = Pattern.compile("[^ ]+").matcher(utf8);
        while (bytes.find()) {
            System.out.println(bytes.start() + "-" + bytes.end() + " " + bytes.group());
        }
    }
}
