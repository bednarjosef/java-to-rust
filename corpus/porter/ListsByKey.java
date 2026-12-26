import java.util.*;

public class ListsByKey {
    record Rule(String name, int limit) {}

    static class Rules {
        private final Map<Character, List<Rule>> byStart = new HashMap<>();
        private final String kind;

        Rules(String kind) {
            this.kind = kind;
            addAll();
        }

        void add(String name, String starts, int limit) {
            if (starts == null) {
                List<Rule> all = byStart.computeIfAbsent(null, c -> new ArrayList<>());
                all.add(new Rule(name, limit));
            } else {
                char[] chars = starts.toCharArray();
                for (int i = 0, n = chars.length; i < n; i++) {
                    Character first = chars[i];
                    if (first == 0) {
                        first = null;
                    }
                    List<Rule> all = byStart.get(first);
                    if (all == null) {
                        all = new ArrayList<>();
                        byStart.put(first, all);
                    }
                    all.add(new Rule(name, limit));
                }
            }
        }

        void addAll() {
            add("number", "-+0123", 20);
            add("word", "abc", 10);
            add("nothing", "\0n", 4);
            add("any", null, 1000);
        }

        String find(String text) {
            List<Rule> rules;
            if (text.isEmpty()) {
                rules = byStart.get('\0');
            } else {
                rules = byStart.get(text.charAt(0));
            }
            if (rules != null) {
                for (Rule r : rules) {
                    if (text.length() <= r.limit()) {
                        return r.name();
                    }
                }
            }
            if (byStart.containsKey(null)) {
                for (Rule r : byStart.get(null)) {
                    if (text.length() <= r.limit()) {
                        return kind + ":" + r.name();
                    }
                }
            }
            return "none";
        }
    }

    static class Settings {
        final Rules rules;
        final int width;
        Settings(Rules rules, int width) { this.rules = rules; this.width = width; }
    }

    static class Reader {
        final Settings settings;
        final Rules rules;
        int count;
        Reader(Settings settings) { this.settings = settings; this.rules = settings.rules; }
        String read(String text) {
            count++;
            return count + "/" + settings.width + " " + rules.find(text);
        }
    }

    public static void main(String[] args) {
        Settings settings = new Settings(new Rules("plain"), 80);
        Reader a = new Reader(settings);
        Reader b = new Reader(settings);
        for (String s : List.of("12", "abc", "", "nil", "something", "+")) {
            System.out.println(a.read(s) + ", " + b.read(s + s));
        }
    }
}
