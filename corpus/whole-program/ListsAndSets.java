import java.util.*;
public class ListsAndSets {
    static int sum(Collection<Integer> all) { int s = 0; for (int n : all) s += n; return s + all.size(); }
    static class Bag extends AbstractCollection<String> {
        private final ArrayList<String> items = new ArrayList<>();
        @Override public boolean add(String s) { return items.add(s); }
        @Override public Iterator<String> iterator() { return items.iterator(); }
        @Override public int size() { return items.size(); }
    }
    interface Policy { Collection<String> stuck(); Set<String> deps(); }
    record Fixed(Set<String> names) implements Policy { public Set<String> stuck() { return names; } public Set<String> deps() { return Set.of("dep"); } }
    record Listed(List<String> names) implements Policy { public List<String> stuck() { return names; } public Set<String> deps() { return Collections.emptySet(); } }
    static Collection<String> pick(boolean first, List<String> a, Set<String> b) { return first ? a : b; }
    static class Node { private Collection<Integer> deps; Node(Collection<Integer> deps) { this.deps = deps; } boolean needs(int n) { return deps.contains(n); } }
    public static void main(String[] args) {
        List<Integer> list = List.of(1, 2, 2);
        Set<Integer> set = new TreeSet<>(list);
        System.out.println(sum(list) + " " + sum(set));
        Bag bag = new Bag();
        for (Policy p : List.of(new Fixed(new LinkedHashSet<>(List.of("a", "b"))), new Listed(List.of("c", "c")))) {
            bag.addAll(p.stuck());
            bag.addAll(p.deps());
        }
        System.out.println(bag + " " + bag.size());
        System.out.println(pick(true, List.of("x"), Set.of("y")) + " " + pick(false, List.of("x"), Set.of("y")));
        System.out.println(new Node(list).needs(2) + " " + new Node(set).needs(5));
    }
}
