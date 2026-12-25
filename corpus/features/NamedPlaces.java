// A field that a test finds there gets a name; the name must not outlive what it stands for.
public class NamedPlaces {
    static class Node {
        int value;
        Node next;

        Node(int value, Node next) {
            this.value = value;
            this.next = next;
        }
    }

    static class Stack {
        Node top;
        int size;

        void push(int value) {
            top = new Node(value, top);
            size++;
        }

        int pop() {
            if (top == null) {
                return -1;
            }
            int v = top.value;
            top = top.next;
            size--;
            return v;
        }

        // The field changes, and is read again after that.
        int popTwo() {
            if (top == null) {
                return -1;
            }
            int first = top.value;
            top = top.next;
            int second = top == null ? 0 : top.value;
            return first * 100 + second;
        }

        // The field changes inside of a loop that also reads it.
        int drain() {
            if (top == null) {
                return -1;
            }
            int sum = top.value;
            while (top != null) {
                sum += top.value;
                top = top.next;
            }
            return sum;
        }

        // A call changes the field.
        int peekPopPeek() {
            if (top == null) {
                return -1;
            }
            int before = top.value;
            pop();
            int after = top == null ? 0 : top.value;
            return before * 100 + after;
        }
    }

    // The object that the field is read from changes, not the field.
    static int second(Node n) {
        if (n.next == null) {
            return -1;
        }
        int a = n.next.value;
        n = n.next;
        int b = n.next == null ? 0 : n.next.value;
        return a * 100 + b;
    }

    static int inside(Node n) {
        int out = 0;
        if (n.next != null) {
            out = n.next.value;
            n = n.next;
            out = out * 100 + (n.next == null ? 7 : n.next.value);
        }
        return out;
    }

    public static void main(String[] args) {
        Stack s = new Stack();
        System.out.println(s.pop() + " " + s.popTwo() + " " + s.drain() + " " + s.peekPopPeek());
        for (int i = 1; i <= 9; i++) {
            s.push(i);
        }
        System.out.println(s.pop() + " " + s.size);
        System.out.println(s.popTwo());
        System.out.println(s.peekPopPeek());
        System.out.println(second(s.top) + " " + inside(s.top));
        System.out.println(second(new Node(1, new Node(2, null))) + " " + inside(new Node(1, new Node(2, null))));
        System.out.println(inside(new Node(1, null)));
        System.out.println(s.drain() + " " + (s.top == null));
    }
}
