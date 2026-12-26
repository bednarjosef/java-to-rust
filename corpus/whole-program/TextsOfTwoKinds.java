import java.util.ArrayList;
import java.util.List;

/** Texts that are kept as such, or as a window on characters that the program fills itself. */
public class TextsOfTwoKinds {
    static final class Window implements CharSequence {
        private final char[] all;
        private int from;
        private int to;

        Window(int size) {
            all = new char[size];
        }

        Window put(char c) {
            all[to++] = c;
            return this;
        }

        Window rest(int n) {
            from += n;
            return this;
        }

        @Override
        public int length() {
            return to - from;
        }

        @Override
        public char charAt(int i) {
            return all[from + i];
        }

        @Override
        public CharSequence subSequence(int a, int b) {
            Window w = new Window(b - a);
            for (int i = a; i < b; i++) {
                w.put(charAt(i));
            }
            return w;
        }

        @Override
        public String toString() {
            return new String(all, from, to - from);
        }
    }

    interface Source {
        CharSequence content(boolean trimmed);
    }

    static class Fixed implements Source {
        final String text;

        Fixed(String text) {
            this.text = text;
        }

        @Override
        public CharSequence content(boolean trimmed) {
            return trimmed ? text.trim() : text;
        }
    }

    static class Filled implements Source {
        final int n;

        Filled(int n) {
            this.n = n;
        }

        @Override
        public CharSequence content(boolean trimmed) {
            Window w = new Window(n + 2);
            w.put(' ');
            for (int i = 0; i < n; i++) {
                w.put((char) ('a' + i));
            }
            w.put(' ');
            return trimmed ? w.rest(1) : w;
        }
    }

    static int blanks(CharSequence s) {
        int n = 0;
        for (int i = 0; i < s.length(); i++) {
            if (s.charAt(i) == ' ') {
                n++;
            }
        }
        return n;
    }

    static char[] chars(CharSequence s) {
        if (s instanceof Window w) {
            char[] out = new char[w.length()];
            System.arraycopy(w.all, w.from, out, 0, out.length);
            return out;
        }
        return s.toString().toCharArray();
    }

    public static void main(String[] args) {
        List<Source> all = new ArrayList<>();
        all.add(new Fixed("  a b "));
        all.add(new Filled(4));
        for (Source s : all) {
            for (boolean trimmed : new boolean[] {true, false}) {
                CharSequence text = s.content(trimmed);
                System.out.println("[" + text + "] " + text.length() + " " + blanks(text) + " " + chars(text).length
                        + " " + text.toString().endsWith(" "));
            }
        }
    }
}
