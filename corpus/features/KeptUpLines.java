/**
 * Two kinds of a source that never take each other's place. One of them has a class of its own in between, with a
 * state and with code that goes on with what every source has.
 */
public class KeptUpLines {
    static abstract class Source {
        abstract int next();

        int skip(int n) {
            int left = n;
            while (left > 0 && next() >= 0) {
                left--;
            }
            return n - left;
        }
    }

    /** What is over cannot be read any more. */
    static abstract class Limited extends Source {
        private boolean over;
        protected int seen;

        boolean isOver() {
            return over;
        }

        void end() {
            over = true;
        }

        int skipTwo() {
            return skip(2);
        }

        String state() {
            return (over ? "over" : "open") + " after " + seen;
        }
    }

    static final class Letters extends Limited {
        private final String text;
        private int at;
        private int lines = 1;

        Letters(String text) {
            this.text = text;
        }

        @Override
        int next() {
            if (isOver() || at >= text.length()) {
                end();
                return -1;
            }
            seen++;
            char c = text.charAt(at++);
            if (c == '\n') {
                lines++;
            }
            return c;
        }

        String upTo(char end) {
            StringBuilder out = new StringBuilder();
            int c = next();
            while (c >= 0 && c != end) {
                out.append((char) c);
                c = next();
            }
            return out.toString();
        }
    }

    static final class Countdown extends Source {
        private int from;

        Countdown(int from) {
            this.from = from;
        }

        @Override
        int next() {
            return from > 0 ? --from : -1;
        }
    }

    static int sum(Countdown c) {
        int sum = 0;
        for (int n = c.next(); n >= 0; n = c.next()) {
            sum += n;
        }
        return sum;
    }

    static void read(Letters letters) {
        System.out.println(letters.upTo(' ') + "|" + letters.skipTwo() + "|" + letters.upTo('\n'));
        System.out.println(letters.state() + " in line " + letters.lines);
        System.out.println(letters.skip(100) + " more, " + letters.state());
    }

    public static void main(String[] args) {
        for (String text : new String[] {"one two\nthree", "a", "x \ny\n\nz"}) {
            read(new Letters(text));
        }
        for (int n = 3; n < 6; n++) {
            Countdown c = new Countdown(n);
            System.out.println(c.skip(n - 2) + " left out, the rest is " + sum(c));
        }
    }
}
