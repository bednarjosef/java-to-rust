/** Tests for what is missing, of what is always there, and of what is not. */
public class NeverMissing {
    static class Node {
        final String name;
        final Node next;

        Node(String name, Node next) {
            this.name = name;
            this.next = next;
        }

        int length() {
            int n = 0;
            for (Node at = this; at != null; at = at.next) {
                n++;
            }
            return n;
        }
    }

    static int lengthOf(Node node) {
        return node == null ? 0 : node.length();
    }

    static String nameOf(Node node) {
        return node == null ? "nobody" : node.name;
    }

    static Node chain(int n) {
        Node out = new Node("last", null);
        for (int i = 0; i < n; i++) {
            out = new Node("n" + i, out);
        }
        return out;
    }

    static Node second(Node node) {
        Node found = new Node("none", null);
        found = node.next;
        return found;
    }

    public static void main(String[] args) {
        Node three = chain(3);
        System.out.println(lengthOf(three) + " " + lengthOf(chain(0)));
        System.out.println(nameOf(three) + " " + nameOf(second(three)) + " " + nameOf(second(chain(0))));
    }
}
