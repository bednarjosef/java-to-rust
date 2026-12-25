import java.util.*;

/** Kinds of objects whose classes have the same name inside of others, and fields of the same name. */
public class KindsOfTheSameName {
    interface Host { int at(); }
    static final class NearHost implements Host { public int at() { return 1; } }
    static final class FarHost implements Host { final int d; FarHost(int d) { this.d = d; } public int at() { return d; } }

    static abstract class Action {
        final String label;
        Action(String label) { this.label = label; }
        abstract Instance start();
    }
    static abstract class Instance {
        int age;
        abstract boolean step();
    }
    static final class Wait extends Action {
        final int ticks;
        Wait(int ticks) { super("wait"); this.ticks = ticks; }
        Instance start() { return new Run(); }
        private final class Run extends Instance {
            int left = ticks;
            boolean step() { age++; return --left <= 0; }
        }
    }
    static final class Jump extends Action {
        final Host host;
        Jump(Host host) { super("jump"); this.host = host; }
        Instance start() { return new Run(); }
        private final class Run extends Instance {
            boolean high;
            boolean step() { age += host.at(); high = !high; return !high; }
        }
    }
    static final class Sing extends Action {
        final String text;
        Sing(String text) { super("sing"); this.text = text; }
        Instance start() { return new Run(text.length()); }
        private static final class Run extends Instance {
            final int length;
            Run(int length) { this.length = length; }
            boolean step() { age += 2; return age >= length; }
        }
    }

    public static void main(String[] args) {
        List<Action> actions = List.of(new Wait(3), new Jump(new NearHost()), new Sing("la la"), new Jump(new FarHost(4)));
        for (Action a : actions) {
            Instance i = a.start();
            int steps = 1;
            while (!i.step()) steps++;
            System.out.println(a.label + " " + steps + " " + i.age);
        }
    }
}
