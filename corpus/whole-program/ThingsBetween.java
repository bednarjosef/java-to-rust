import java.util.*;
public class ThingsBetween {
    static class Names implements Iterable<String> {
        private final List<String> names = new ArrayList<>();
        private final List<Integer> values = new ArrayList<>();
        void add(String n, int v) { names.add(n); values.add(v); }
        public Iterator<String> iterator() { return names.iterator(); }
        String shown() {
            StringBuilder out = new StringBuilder("{");
            Iterator<String> name = names.iterator();
            Iterator<Integer> value = values.iterator();
            if (name.hasNext()) {
                out.append(name.next()).append('=');
                out.append(value.next());
                while (name.hasNext()) {
                    out.append(", ");
                    out.append(name.next()).append('=');
                    out.append(value.next());
                }
            }
            return out.append('}').toString();
        }
    }
    static final class Down implements Iterator<Integer> {
        int at;
        Down(int from) { at = from; }
        public boolean hasNext() { return at > 0; }
        public Integer next() { return at--; }
    }
    static int sum(Iterator<Integer> it) { int s = 0; while (it.hasNext()) s += it.next(); return s; }
    static String joined(Iterable<String> all) {
        StringBuilder out = new StringBuilder();
        Iterator<String> it = all.iterator();
        if (it.hasNext()) {
            String first = it.next();
            out.append(first.toUpperCase());
            while (it.hasNext()) {
                out.append('/');
                String next = it.next();
                out.append(next.toUpperCase());
            }
        }
        return out.toString();
    }
    public static void main(String[] args) {
        Names n = new Names();
        System.out.println(n.shown() + joined(n));
        n.add("one", 1);
        System.out.println(n.shown() + joined(n));
        n.add("two", 2); n.add("three", 3);
        System.out.println(n.shown() + joined(n));
        for (String s : n) System.out.print(s + " ");
        System.out.println(sum(new Down(4)) + sum(List.of(1, 2, 3).iterator()));
    }
}
