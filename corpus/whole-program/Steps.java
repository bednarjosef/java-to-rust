import java.util.*;

/** A program of steps that point at each other: what they all begin with is found by following them. */
public class Steps {
    static final int LETTER = 1;
    static final int JUMP = 2;
    static final int DONE = 3;

    static final class Step {
        int op;
        int out;
        int[] letters;

        Step(int op, int out, int... letters) {
            this.op = op;
            this.out = out;
            this.letters = letters;
        }
    }

    static final class Code {
        final List<Step> steps = new ArrayList<>();
        /** Those that are still to be told where they lead. */
        final Deque<Step> open = new ArrayDeque<>();
        int start;

        int add(int op, int... letters) {
            Step s = new Step(op, 0, letters);
            steps.add(s);
            if (op != DONE) open.push(s);
            return steps.size() - 1;
        }

        Step skip(int at) {
            Step s = steps.get(at);
            while (s.op == JUMP) {
                s = steps.get(at);
                at = s.out;
            }
            return s;
        }

        boolean prefix(StringBuilder out) {
            Step s = skip(start);
            if (s.op != LETTER || s.letters.length != 1) return s.op == DONE;
            while (s.op == LETTER && s.letters.length == 1 && s.letters[0] > 'a') {
                out.appendCodePoint(s.letters[0]);
                s = skip(s.out);
            }
            return s.op == DONE;
        }
    }

    static Code code(String text) {
        Code code = new Code();
        int last = -1;
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            int at = c == '.' ? code.add(LETTER, 'x', 'y') : c == '-' ? code.add(JUMP) : code.add(LETTER, c);
            if (c == '-') code.open.peek().letters = new int[] {i};
            last = at;
        }
        int done = code.add(DONE);
        for (Step s : code.open) s.out = done--;
        code.start = Math.min(0, last + 1);
        return code;
    }

    public static void main(String[] args) {
        for (String s : new String[] {"hello", "he-lp", "h.t", "", ".x", "-", "zap"}) {
            StringBuilder out = new StringBuilder();
            boolean all = code(s).prefix(out);
            System.out.println("'" + s + "' begins with '" + out + "' " + all);
        }
    }
}
