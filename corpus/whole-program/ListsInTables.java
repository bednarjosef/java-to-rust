import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** Tables of lists and sets that are written out, and methods that give such lists. */
public class ListsInTables {
    static final Map<String, List<String>> ROADS = Map.of(
        "Brno", List.of("Praha", "Ostrava", "Olomouc"), "Praha", List.of("Brno", "Plzen"), "Olomouc", List.of("Ostrava"));
    static final Map<String, Set<String>> READS = Map.of("cat", Set.of("name", "age"), "dog", Set.of("name", "breed"));
    static final Map<Integer, int[]> STEPS = new HashMap<>();
    static final List<Set<String>> GROUPS = List.of(Set.of("x"), Set.of("y", "z"));

    static {
        STEPS.put(1, new int[] {1, 0});
        STEPS.put(2, new int[] {0, 1});
    }

    static List<String> next(String n) {
        return switch (n) {
            case "a" -> List.of("b", "c");
            case "b" -> List.of("c");
            default -> List.of();
        };
    }

    static int reach(String from, Set<String> seen) {
        if (!seen.add(from)) return 0;
        int n = 1;
        for (String to : ROADS.getOrDefault(from, List.of())) n += reach(to, seen);
        return n;
    }

    static List<String> path(String from) {
        List<String> out = new ArrayList<>();
        Deque<String> left = new ArrayDeque<>(List.of(from));
        while (!left.isEmpty()) {
            String at = left.poll();
            if (out.contains(at)) continue;
            out.add(at);
            List<String> roads = ROADS.get(at);
            if (roads != null) left.addAll(roads);
        }
        return out;
    }

    public static void main(String[] args) {
        String start = "Brno";
        for (String s : next("a")) System.out.println(s + next(s).size());
        System.out.println(reach(start, new HashSet<>()) + " " + path(start));
        Set<String> reads = READS.get("cat");
        for (String column : new String[] {"name", "breed"}) {
            if (!reads.contains(column)) System.out.println("cat has no " + column);
        }
        System.out.println(READS.containsKey("cow") + " " + STEPS.get(2)[1] + " " + GROUPS.get(1).contains("z"));
    }
}
