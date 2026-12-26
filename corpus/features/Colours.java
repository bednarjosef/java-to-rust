/** Texts with characters that a Rust text has to write out. */
public class Colours {
    static final String RED = "\u001b[31m";
    static final String RESET = "\u001b[0m";

    static class Mark {
        final char sign;
        final int n;

        Mark(char sign, int n) {
            this.sign = sign;
            this.n = n;
        }

        @Override
        public String toString() {
            return "\u001b{" + n + "}" + '\u0007' + sign;
        }
    }

    static String red(String text) {
        return RED + text + RESET;
    }

    static String framed(int n) {
        return "\u001b[" + n + "m{" + n + "}" + RESET + '\uffff';
    }

    public static void main(String[] args) {
        System.out.println(red("stop") + framed(4) + new Mark('x', 3));
        char last = '\uffff';
        System.out.println((int) last + " " + "a\uffff".indexOf(last) + " {" + framed(5).length() + "}\u001b[0m");
    }
}
