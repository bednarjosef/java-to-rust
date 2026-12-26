/** Builders where any text can stand. */
public class TextStillGrowing {
    interface Named {
        CharSequence name();
    }

    record Plain(String word) implements Named {
        public String name() { return word; }
    }

    static class Path implements Named {
        private final StringBuilder text = new StringBuilder();

        Path then(CharSequence part) {
            text.append(part).append('/');
            return this;
        }

        public StringBuilder name() { return text; }

        boolean isUnder(CharSequence start) {
            return startsWith(text, start);
        }
    }

    static int slashes(CharSequence s) {
        int count = 0;
        for (int i = 0; i < s.length(); i++) {
            if (s.charAt(i) == '/') count++;
        }
        return count;
    }

    static boolean startsWith(CharSequence text, CharSequence start) {
        if (start.length() > text.length()) return false;
        for (int i = 0; i < start.length(); i++) {
            if (text.charAt(i) != start.charAt(i)) return false;
        }
        return true;
    }

    static CharSequence longer(CharSequence one, CharSequence other) {
        return one.length() >= other.length() ? one : other;
    }

    static String twice(CharSequence s) {
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < 2; i++) out.append(s).append('.');
        return out.toString();
    }

    static void show(Named named) {
        System.out.println(named.name() + " " + slashes(named.name()) + " " + named.name().length());
    }

    public static void main(String[] args) {
        Path path = new Path().then("usr").then(new StringBuilder("lo").append("cal"));
        show(new Plain("just/this"));
        show(path);
        path.name().append("bin");
        show(path);
        System.out.println(path.isUnder("usr/") + " " + path.isUnder(new StringBuilder("bin")));
        StringBuilder sb = new StringBuilder("abc");
        System.out.println(twice(sb) + longer(sb, "ab") + longer("abcd", sb));
        CharSequence now = sb;
        System.out.println(now.length() + " " + now.charAt(0));
        sb.append("de");
        CharSequence chosen = args.length > 5 ? "none" : sb;
        System.out.println(chosen + "!");
    }
}
