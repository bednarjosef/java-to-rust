import java.util.*;
import java.util.function.*;
import java.util.stream.*;

/** Objects of one kind found among others by a class that is handed on. */
public class KindsAsked {
    static abstract class Ref {
        final int depth;
        Ref(int depth) { this.depth = depth; }
    }
    static class ThisRef extends Ref {
        ThisRef() { super(0); }
        @Override public String toString() { return "this"; }
    }
    static class VarRef extends Ref {
        final String name;
        VarRef(String name, int depth) { super(depth); this.name = name; }
        @Override public String toString() { return name + depth; }
    }
    static class Refs<T extends Ref> extends AbstractSet<T> {
        private final List<T> held = new ArrayList<>();
        @Override public boolean add(T t) { return held.contains(t) ? false : held.add(t); }
        @Override public int size() { return held.size(); }
        @Override public Iterator<T> iterator() { return held.iterator(); }
        public <K extends Ref> Stream<K> find(Class<K> kind) { return find(kind, r -> true); }
        public <K extends Ref> Stream<K> find(Class<K> kind, Predicate<? super K> test) {
            return stream().filter(kind::isInstance).map(kind::cast).filter(test).collect(Collectors.toList()).stream();
        }
        public <K extends Ref> boolean remove(Class<K> kind, Predicate<? super K> test) {
            List<K> found = find(kind, test).collect(Collectors.toList());
            found.forEach(held::remove);
            return !found.isEmpty();
        }
    }
    public static void main(String[] args) {
        Refs<Ref> refs = new Refs<>();
        refs.add(new ThisRef());
        refs.add(new VarRef("a", 1));
        refs.add(new VarRef("b", 2));
        System.out.println(refs.find(VarRef.class).map(v -> v.name).collect(Collectors.joining(",")));
        System.out.println(refs.find(ThisRef.class).count());
        System.out.println(refs.remove(VarRef.class, v -> v.depth > 1) + " " + refs.size());
        System.out.println(refs.remove(ThisRef.class, r -> r.depth > 0) + " " + refs);
    }
}
