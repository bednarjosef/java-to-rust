import java.util.*;
import java.util.function.*;

public class AskedByInterface {
    interface Queries {
        List<Integer> near(int at);
        default boolean slowed(int unit) { return false; }
        default int limit() { return 3; }
    }
    interface Many extends Queries { int best(int at); }
    interface Timed { int asked(); default int twice() { return asked() * 2; } }
    static final class Chain implements Many, Timed {
        @Override public int best(int at) { return Picker.pick(this, at); }
        @Override public int asked() { return asked; }
        IntPredicate slowed = u -> false; int asked; Chain next; final List<Integer> units = new ArrayList<>();
        @Override public List<Integer> near(int at) {
            asked++;
            List<Integer> found = new ArrayList<>();
            for (int u : units) { if (Math.abs(u - at) < limit()) { found.add(u); } }
            return found;
        }
        @Override public boolean slowed(int unit) { return slowed.test(unit); }
        void run() { System.out.println(Picker.both(this, asked) + " " + Picker.late(this)); if (next != null && next.asked < 3) { next.run(); } }
    }
    static final class Picker {
        static int priority(int unit, Queries queries) { return queries.slowed(unit) ? 1 : 2; }
        static int both(Many many, int at) { return many.best(at) + Picker.priority(at, many); }
        static int late(Timed timed) { return timed.twice(); }
        static int pick(Queries queries, int at) {
            int best = -1, most = 0;
            for (int u : queries.near(at)) {
                int p = priority(u, queries) * 10 + u;
                if (p > most) { most = p; best = u; }
            }
            return best;
        }
    }
    public static void main(String[] args) {
        Chain a = new Chain(), b = new Chain();
        a.next = b; b.next = a;
        a.units.addAll(List.of(0, 1, 2, 5)); b.units.addAll(List.of(1, 3));
        a.slowed = u -> b.units.contains(u);
        a.run(); b.units.add(0); b.run();
        List<Chain> all = List.of(a, b, a);
        for (Chain c : all) { c.units.add(4); c.run(); }
    }
}
