import java.util.ArrayList;
import java.util.List;

public class FramesFilled {
    static class Frame {
        int pc;
        String[] locals;
        String[] stack;
        Frame last;
    }

    static class Namer {
        final List<Frame> asked = new ArrayList<>();
        int made;

        String name(String of, int depth) {
            if (depth > 0) {
                Frame inner = frame(new String[] {of, null, "x"}, depth - 1);
                asked.add(inner);
                return of + inner.stack.length;
            }
            return of.trim();
        }

        Frame frame(String[] types, int depth) {
            Frame frame = new Frame();
            frame.pc = made++;
            int count = 0;
            for (String t : types) {
                if (t != null) {
                    count++;
                }
            }
            frame.stack = new String[count];
            count = 0;
            for (String t : types) {
                if (t != null) {
                    frame.stack[count++] = name(t, depth);
                }
            }
            frame.locals = new String[2];
            frame.locals[1] = name(" last ", 0);
            frame.last = asked.isEmpty() ? null : asked.get(asked.size() - 1);
            return frame;
        }
    }

    public static void main(String[] args) {
        Namer namer = new Namer();
        Frame f = namer.frame(new String[] {"a", null, "b "}, 2);
        System.out.println(String.join(",", f.stack) + " " + f.pc + " " + f.locals[1] + " " + f.locals[0]);
        for (Frame g = f.last; g != null && g.pc > 0; g = g.last) {
            System.out.println(g.pc + " " + String.join(",", g.stack));
        }
        System.out.println(namer.made + " " + namer.asked.size());
    }
}
