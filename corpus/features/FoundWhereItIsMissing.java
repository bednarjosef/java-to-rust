public class FoundWhereItIsMissing {
    static class Node { final String key; final Node next; Node(String k, Node n) { key = k; next = n; } }
    static String find(Node first) {
        String k;
        for (Node e = first; e != null; e = e.next) {
            if ((k = e.key) == null) return "found " + k;
        }
        return "absent ";
    }
    static String find2(Node first, String key) {
        String k;
        for (Node e = first; e != null; e = e.next) {
            if ((k = e.key) != null && k.length() > 2) return "found " + k;
        }
        return "absent ";
    }
    public static void main(String[] args) {
        Node n = new Node("a", new Node("b", new Node(args.length > 4 ? "" : null, null)));
        System.out.println(find(n) + find2(n, "a"));
    }
}
