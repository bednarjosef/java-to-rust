public class NothingThere {
    static final class Node { Node next; }
    static Node nextOf(Node a) {
        Node s;
        return (s = a).next;
    }
    static Node nextOf2(Node a) {
        return a.next;
    }
    public static void main(String[] args) {
        try { nextOf(null); } catch (NullPointerException e) { System.out.println("1"); }
        try { nextOf2(null); } catch (NullPointerException e) { System.out.println("2"); }
        System.out.println(nextOf(new Node()) == null);
        System.out.println(nextOf2(new Node()) == null);
    }
}
