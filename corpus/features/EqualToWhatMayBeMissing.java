public class EqualToWhatMayBeMissing {
    static final class P {
        final int x;
        P(int x) { this.x = x; }
        @Override public boolean equals(Object o) { return o instanceof P p && p.x == x; }
        @Override public int hashCode() { return x; }
    }
    static final class Q {
        final int x; final String name;
        Q(int x, String name) { this.x = x; this.name = name; }
        @Override public boolean equals(Object o) {
            if (this == o) return true;
            if (o == null || getClass() != o.getClass()) return false;
            Q q = (Q) o;
            return x == q.x && name.equals(q.name);
        }
        @Override public int hashCode() { return x; }
    }
    static P find(P[] all, int x) {
        for (P p : all) if (p.x == x) return p;
        return null;
    }
    static Q named(Q[] all, String name) {
        for (Q p : all) if (p.name.equals(name)) return p;
        return null;
    }
    public static void main(String[] args) {
        P[] all = {new P(1), new P(2), new P(3)};
        P one = new P(2);
        for (int i = 0; i < 5; i++) System.out.print(one.equals(find(all, i)) + " ");
        System.out.println();
        Q[] some = {new Q(1, "a"), new Q(2, "b")};
        Q two = new Q(2, "b");
        for (String n : new String[] {"a", "b", "c"}) System.out.print(two.equals(named(some, n)) + " ");
        System.out.println();
    }
}
