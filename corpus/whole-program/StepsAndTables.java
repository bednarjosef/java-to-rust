import java.util.*;
import java.util.function.*;

/** Steps of two kinds that a world runs, tables filled on demand, and functions chosen by a test. */
public class StepsAndTables {
    static final int BOTTOM = 0, TOP = 1;
    static abstract class Step {
        int ticks;
        abstract boolean run(World w);
    }
    static class Chain extends Step {
        final List<Integer> delays;
        final List<String> filters;
        private int hops;
        String last = "";
        Chain(List<Integer> delays, List<String> filters) { this.delays = delays; this.filters = filters; }
        int getHops() { return hops; }
        boolean run(World w) {
            int delay = delays.isEmpty() ? 0 : delays.get(Math.min(hops, delays.size()) - 1);
            ticks += delay;
            hops++;
            last = filters.get(Math.min(hops, filters.size()) - 1);
            w.log(last + ":" + ticks);
            for (int id : w.near(ticks % 5, last)) w.log("near " + id);
            return hops < 4;
        }
        void start() { hops = 1; }
    }
    static class Wait extends Step {
        final int until;
        Wait(int until) { this.until = until; }
        boolean run(World w) { ticks++; return ticks < until; }
    }
    static class World {
        final StringBuilder out = new StringBuilder();
        final Map<String, List<Integer>> tables = new HashMap<>();
        final Map<String, Integer> made = new TreeMap<>();
        int runs;
        void log(String s) { out.append(s).append('\n'); }
        List<Integer> table(String name) {
            List<Integer> t = tables.get(name);
            if (t == null) throw new IllegalStateException("no table " + name);
            return t;
        }
        int[] near(int radius, String filter) {
            int count = 0;
            int[] all = new int[8];
            for (int i = 0; i < 8; i++) if (i % (radius + 1) == filter.length() % 2) all[count++] = i;
            return Arrays.copyOf(all, count);
        }
        int build(String name) { runs++; return table(name).get(0) * 10; }
        int made(String name) { return made.computeIfAbsent(name, this::build); }
        boolean summoner(String name) { return name != null && table("chars").contains(name.length()); }
    }
    static int scaled(int v, IntUnaryOperator f) { return f.applyAsInt(v) + 1; }
    static int place(int side, Predicate<Integer> placed) { int n = 0; for (int i = 0; i < 6; i++) if (placed.test(i)) n += i + side; return n; }
    static int[] kings(Predicate<Integer> placed) {
        int[] kings = new int[2];
        for (int side : new int[] {BOTTOM, TOP}) kings[side] = place(side, placed);
        return kings;
    }
    public static void main(String[] args) {
        World w = new World();
        w.tables.put("chars", new ArrayList<>(List.of(4, 6)));
        w.tables.put("b", new ArrayList<>(List.of(7)));
        Chain c = new Chain(List.of(3, 5), List.of("one", "four"));
        c.start();
        List<Step> steps = new ArrayList<>(List.of(c, new Wait(3)));
        while (!steps.isEmpty()) steps.removeIf(s -> !s.run(w));
        System.out.print(w.out);
        System.out.println(c.getHops() + " " + c.last);
        System.out.println(w.made("b") + w.made("b") + w.made("chars") + " " + w.runs + " " + w.made);
        System.out.println(w.summoner("four") + " " + w.summoner("fives") + " " + w.summoner(null));
        int by = args.length + 3;
        System.out.println(scaled(4, by > 5 ? x -> x * by : IntUnaryOperator.identity()) + " " + scaled(4, by < 5 ? x -> x * by : IntUnaryOperator.identity()));
        System.out.println(Arrays.toString(kings(i -> i % 2 == 0)) + Arrays.toString(kings(i -> true)));
        try { w.made("none"); } catch (IllegalStateException e) { System.out.println(e.getMessage() + " " + w.runs); }
    }
}
