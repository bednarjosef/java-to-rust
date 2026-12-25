import java.util.*;
import java.util.stream.*;

/** Classes in variables: what is tested for them, counted by them and named after them. */
public class KeptClasses {
    static abstract class Node {
        final String name;
        Node(String name) { this.name = name; }
        <T extends Node> List<T> in(List<Node> all, Class<T> type) {
            List<T> out = new ArrayList<>();
            for (Node n : all) if (type.isInstance(n) && n != this) out.add(type.cast(n));
            return out;
        }
    }
    static class Leaf extends Node { final int size; Leaf(String name, int size) { super(name); this.size = size; } }
    static class Remark extends Leaf { Remark(String name) { super(name, 0); } }
    static class Branch extends Node { final int width; Branch(String name, int width) { super(name); this.width = width; } }
    static class Walk<T extends Node> {
        final Class<T> type;
        final List<Node> all;
        int at;
        Walk(Class<T> type, List<Node> all) { this.type = type; this.all = all; }
        T next() {
            while (at < all.size()) { Node n = all.get(at++); if (type.isInstance(n)) return type.cast(n); }
            return null;
        }
    }
    static class Test {
        final Class<? extends Node> type;
        final String said;
        Test(Class<? extends Node> type, String said) { this.type = type; this.said = said; }
        boolean passes(Node n) { return type.isInstance(n); }
        @Override public String toString() { return said + "/" + type.getSimpleName(); }
    }
    static <T extends Node> int count(List<Node> all, Class<T> type) {
        return (int) all.stream().filter(type::isInstance).map(type::cast).filter(t -> t.name.length() > 1).count();
    }
    public static void main(String[] args) {
        List<Node> all = List.of(new Leaf("one", 3), new Branch("two", 5), new Remark("three"), new Leaf("f", 9), new Branch("five", 2));
        for (Leaf l : all.get(0).in(all, Leaf.class)) System.out.print(l.name + l.size + " ");
        for (Branch b : all.get(0).in(all, Branch.class)) System.out.print(b.name + b.width + " ");
        System.out.println(count(all, Leaf.class) + " " + count(all, Node.class));
        Walk<Branch> walk = new Walk<>(Branch.class, all);
        System.out.println(walk.next().width + walk.next().width + " " + walk.next());
        for (Test t : List.of(new Test(Leaf.class, "leaf"), new Test(Remark.class, "remark"), new Test(Branch.class, "branch")))
            System.out.println(t + " " + all.stream().filter(t::passes).map(n -> n.name).collect(Collectors.joining(",")));
        Map<Class<?>, Integer> counts = new HashMap<>();
        for (Node n : all) counts.merge(n.getClass(), 1, Integer::sum);
        System.out.println(counts.get(Leaf.class) + " " + counts.get(Remark.class) + " " + counts.getOrDefault(Node.class, 0));
        Class<?> last = all.get(4).getClass();
        System.out.println(last.getName() + " " + (last == Branch.class) + last.equals(all.get(0).getClass()) + " " + last);
    }
}
