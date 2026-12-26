public class TableWithOwnRows {
    static class Node<K, V> { final K key; V value; Node<K, V> next; Node(K k, V v, Node<K, V> n) { key = k; value = v; next = n; } }
    static class Table<K, V> {
        Node<K, V>[] rows = new Node[8]; int size;
        V get(K key) {
            K k;
            for (Node<K, V> e = rows[(key == null ? 0 : key.hashCode()) & 7]; e != null; e = e.next) {
                if ((k = e.key) == key || (key != null && key.equals(k))) return e.value;
            }
            return null;
        }
        void put(K key, V value) {
            int i = (key == null ? 0 : key.hashCode()) & 7;
            for (Node<K, V> e = rows[i]; e != null; e = e.next) if (e.key == key || e.key.equals(key)) { e.value = value; return; }
            rows[i] = new Node<>(key, value, rows[i]); size++;
        }
        boolean holds(V value) {
            for (Node<K, V> r : rows) for (Node<K, V> e = r; e != null; e = e.next) if (value == null ? e.value == null : value.equals(e.value)) return true;
            return false;
        }
    }
    static class P { final int x; P(int x) { this.x = x; } public boolean equals(Object o) { return o instanceof P p && p.x == x; } public int hashCode() { return x; } }
    static boolean same(P a, P b) { return a == b || a != null && a.equals(b); }
    static boolean other(P a, P b) { return a != b && (a == null || !a.equals(b)); }
    static boolean texts(String a, String b) { return a == b || a.equals(b); }
    static boolean both(String a, String b) { return a == b || (a != null && a.equals(b)); }
    public static void main(String[] args) {
        Table<String, Integer> t = new Table<>(); t.put("a", 1); t.put("b", 2); t.put("a", 3);
        System.out.println(t.get("a") + " " + t.get("c") + " " + t.get("b") + " " + t.size + t.holds(2) + t.holds(9));
        Table<P, String> q = new Table<>(); q.put(new P(1), "x"); q.put(new P(9), "y");
        System.out.println(q.get(new P(1)) + q.get(new P(9)) + q.get(new P(2)));
        P p = new P(3);
        System.out.println(same(p, new P(3)) + " " + same(p, null) + " " + same(null, null) + " " + other(p, new P(4)) + " " + other(null, p) + " " + other(p, p));
        System.out.println(texts("a", args.length > 0 ? null : "a") + " " + both(null, null) + " " + both("x", null) + both("x", args.length + ""));
    }
}
