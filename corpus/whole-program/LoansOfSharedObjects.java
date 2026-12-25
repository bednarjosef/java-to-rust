import java.util.*;
import java.util.function.*;

/** Large objects and functions that several others keep, lent to methods where they can be missing. */
public class LoansOfSharedObjects {
    record Filter(String name, List<Integer> kinds, List<String> tags, int side) {
        boolean takes(Unit u) { return (side == 0 || u.side == side) && kinds.contains(u.kind); }
    }
    static final class Unit {
        final int kind, side;
        int hits;
        Unit(int k, int s) { kind = k; side = s; }
    }
    interface Action { void run(World w); }
    static final class Hit implements Action {
        final Filter filter; final int amount; final IntSupplier condition;
        Hit(Filter f, int a, IntSupplier c) { filter = f; amount = a; condition = c; }
        public void run(World w) {
            if (!holds(condition, true)) return;
            for (Unit u : w.collect(filter, 10)) u.hits += amount;
        }
    }
    static final class Mark implements Action {
        final Filter filter; final String text;
        Mark(Filter f, String t) { filter = f; text = t; }
        public void run(World w) { w.log.add(text + ":" + w.collect(filter, 2).size() + (filter == null ? "" : filter.name())); }
    }
    static boolean holds(IntSupplier condition, boolean otherwise) {
        return condition == null ? otherwise : condition.getAsInt() != 0;
    }
    static final class World {
        final List<Unit> units = new ArrayList<>();
        final List<String> log = new ArrayList<>();
        List<Unit> collect(Filter filter, int most) {
            List<Unit> out = new ArrayList<>();
            for (Unit u : units) if ((filter == null || filter.takes(u)) && out.size() < most) out.add(u);
            return out;
        }
    }
    public static void main(String[] args) {
        World w = new World();
        for (int i = 0; i < 6; i++) w.units.add(new Unit(i % 3, i % 2));
        Filter own = new Filter("own", List.of(0, 1), List.of("a", "b"), 1);
        Filter all = new Filter("all", List.of(0, 1, 2), List.of("c"), 0);
        int[] turn = {0};
        List<Action> actions = new ArrayList<>();
        actions.add(new Hit(own, 2, () -> turn[0] % 2));
        actions.add(new Hit(all, 1, null));
        actions.add(new Mark(own, "own"));
        actions.add(new Mark(null, "none"));
        actions.add(new Hit(null, 5, () -> turn[0] > 2 ? 1 : 0));
        for (int t = 0; t < 4; t++) { turn[0] = t; for (Action a : actions) a.run(w); }
        StringBuilder sb = new StringBuilder();
        for (Unit u : w.units) sb.append(u.hits).append(' ');
        System.out.println(sb.toString().trim() + " " + w.log);
    }
}
