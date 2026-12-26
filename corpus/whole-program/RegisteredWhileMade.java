import java.util.ArrayList;
import java.util.List;

/** Objects that somebody else has before `new` is done, and that change after that. */
public class RegisteredWhileMade {
    static final List<Item> ITEMS = new ArrayList<>();

    static class Item {
        final String name;
        int uses;

        Item(String name) {
            this.name = name;
            ITEMS.add(this);
        }
    }

    static class Node {
        final List<Node> parts = new ArrayList<>();
        Node around;
        int size = 1;

        Node(Node around) {
            this.around = around;
            enter();
        }

        private void enter() {
            if (around != null) {
                around.parts.add(this);
            }
        }

        int total() {
            int total = size;
            for (Node part : parts) {
                total += part.total();
            }
            return total;
        }
    }

    static void use(String name, int times) {
        Item item = new Item(name);
        item.uses = times;
        item.uses++;
    }

    public static void main(String[] args) {
        use("rope", 2);
        use("axe", 5);
        for (Item item : ITEMS) {
            System.out.println(item.name + " " + item.uses);
        }
        Node root = new Node(null);
        for (int i = 0; i < 3; i++) {
            Node part = new Node(root);
            part.size = 10 * i;
            Node small = new Node(part);
            small.size += i;
        }
        System.out.println(root.total() + " " + root.parts.size());
    }
}
