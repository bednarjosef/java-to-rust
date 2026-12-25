// Maps and sets by identity, copied arrays, plain objects as locks, and maps made of entries.
import java.util.*;
import java.util.function.*;
import java.util.stream.*;

public class IdentityMapsAndCopies {
    interface Unit {
        String name();
    }

    static class Troop implements Unit {
        final String name;
        int hits;

        Troop(String name) {
            this.name = name;
        }

        public String name() {
            return name;
        }
    }

    static final Object LOCK = new Object();
    static final Map<String, Integer> COST = Map.ofEntries(Map.entry("knight", 3), Map.entry("giant", 5));

    static int[] doubled(int[] from) {
        int[] out = from.clone();
        for (int i = 0; i < out.length; i++) {
            out[i] *= 2;
        }
        return out;
    }

    static int apply(IntUnaryOperator f, int x) {
        return f.applyAsInt(x);
    }

    public static void main(String[] args) {
        int[] a = {1, 2, 3};
        System.out.println(Arrays.toString(doubled(a)) + Arrays.toString(a));
        System.out.println(COST.get("knight") + COST.getOrDefault("giant", 0));
        Map<Unit, Integer> seen = new IdentityHashMap<>();
        Troop one = new Troop("a");
        Troop two = new Troop("a");
        seen.put(one, 1);
        seen.put(two, 2);
        System.out.println(seen.size() + " " + seen.get(two) + " " + seen.containsKey(one));
        Set<Troop> asked = Collections.newSetFromMap(new IdentityHashMap<>());
        System.out.println(asked.add(one) + " " + asked.add(one) + " " + asked.add(two));
        System.out.println(apply(IntUnaryOperator.identity(), 4) + apply(x -> x + 1, 4));
        synchronized (LOCK) {
            System.out.println("locked");
        }
        Boolean ready = args.length > 0 ? Boolean.TRUE : Boolean.FALSE;
        System.out.println(ready);
        Map<String, Integer> lengths = Stream.of("x", "yy").collect(Collectors.toUnmodifiableMap(s -> s, String::length));
        System.out.println(lengths.get("yy"));
        String[][] grid = {{"a"}, {"b"}};
        String[][] copy = grid.clone();
        copy[0] = new String[] {"c"};
        System.out.println(grid[0][0] + copy[0][0]);
    }
}
