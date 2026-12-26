/** Builders handed on as texts: to methods that look at them, from methods that made them, and kept once they are done. */
public class BuildersAsSequences {
    static int vowels(CharSequence text) {
        int n = 0;
        for (int i = 0; i < text.length(); i++) if ("aeiou".indexOf(text.charAt(i)) >= 0) n++;
        return n;
    }
    static CharSequence made(int n) {
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < n; i++) b.append(i);
        return b;
    }
    static CharSequence either(String s) {
        return s.isEmpty() ? new StringBuilder("empty") : s;
    }
    public static void main(String[] args) {
        StringBuilder b = new StringBuilder("hello");
        System.out.println(vowels(b) + vowels("aaa"));
        b.append("a");
        System.out.println(vowels(b));
        System.out.println(made(5) + " " + either("") + either("x"));
        CharSequence kept = b;
        System.out.println(kept.length() + " " + kept);
        System.out.println(b);
        for (String name : new String[] {"a", "bc"}) {
            StringBuilder line = new StringBuilder(name);
            line.append(made(2));
            CharSequence shown = line;
            System.out.println(shown + "/" + vowels(line));
        }
    }
}
