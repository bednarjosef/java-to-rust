/** What a field holds has a name in each branch, up to where the branch changes the field. */
public class HeldInBranches {
    static final class Node {
        final int key;
        Node next;
        Node prev;

        Node(int key) {
            this.key = key;
        }
    }

    static final class Chain {
        Node head;
        Node tail;
        int size;

        void add(int key) {
            if (head == null) {
                head = new Node(key);
                tail = head;
            } else if (head.key > key) {
                Node made = new Node(key);
                made.next = head;
                head.prev = made;
                head = made;
            } else {
                Node made = new Node(key);
                tail.next = made;
                made.prev = tail;
                tail = made;
            }
            size++;
        }

        int drop() {
            if (head == null) {
                return -1;
            }
            int key = head.key;
            head = head.next;
            if (head != null) {
                head.prev = null;
            }
            size--;
            return key;
        }

        String back() {
            StringBuilder out = new StringBuilder();
            for (Node at = tail; at != null; at = at.prev) {
                out.append(at.key).append(' ');
            }
            return out.toString();
        }
    }

    static String name(Node n, int least) {
        if (n == null) {
            System.out.println("none");
            return "none";
        } else if (n.key < least) {
            return "few";
        } else if (n.key > 5 && least > 0) {
            return "many" + n.key;
        }
        return "some" + n.key;
    }

    public static void main(String[] args) {
        Chain chain = new Chain();
        for (int k : new int[] {4, 2, 7, 1}) {
            chain.add(k);
        }
        System.out.println(chain.back() + chain.drop() + " " + chain.drop() + " " + chain.size);
        System.out.println(name(chain.head, 1) + name(chain.tail.next, 2) + name(chain.head, 6));
        System.out.println(name(new Node(8), 1));
    }
}
