import java.util.*;
/** Tables that a block fills when the program starts, and that more is put into. */
public class TablesFilledAtStart {
    static final Set<String> A = new HashSet<>();
    static final Set<String> B = Set.of("x", "y");
    static final Map<String, Integer> M = new HashMap<>();
    static final Map<String, Integer> C = Map.of("a", 1);
    static { A.add("k"); A.addAll(B); M.putAll(C); Collections.addAll(A, "p", "q"); M.put("z", 2); }
    public static void main(String[] args) {
        Set<String> both = new HashSet<>(B);
        both.addAll(B);
        both.removeAll(B);
        both.retainAll(B);
        for (String s : B) System.out.println(s.length());
        System.out.println(both.containsAll(B) + " " + B.containsAll(both) + B.size() + B.isEmpty());
        System.out.println(M.get("a") + M.getOrDefault("b", 3) + " " + M.containsKey("c") + M.size() + M.isEmpty());
        for (String k : M.keySet()) System.out.println(k.length());
        for (Map.Entry<String, Integer> e : M.entrySet()) System.out.println(e.getValue());
        System.out.println(B.stream().filter(x -> x.length() > 0).count() + " " + A.contains("k"));
        List<String> l = new ArrayList<>(B);
        System.out.println(l.size() + "" + args.length);
        Object key = "a";
        System.out.println(M.get(key));
    }
}
