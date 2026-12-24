import java.util.ArrayList;
import java.util.List;

/** Objects that refer to one another, made round by round: which of them outlive their round. */
public class PoolRounds {
    static class Node {
        final String name;
        Node friend;
        int visits;

        Node(String name) {
            this.name = name;
        }

        void meet(Node other) {
            friend = other;
            other.friend = this;
            visits++;
            other.visits += 2;
        }

        String describe() {
            return name + "(" + visits + (friend == null ? "" : ", " + friend.name) + ")";
        }
    }

    static class Group {
        final List<Node> nodes = new ArrayList<>();

        Node add(String name) {
            Node node = new Node(name);
            if (!nodes.isEmpty()) {
                node.meet(nodes.get(nodes.size() - 1));
            }
            nodes.add(node);
            return node;
        }

        List<Node> grow(String name) {
            add(name);
            add(name + "'");
            return nodes;
        }
    }

    /** Like a node, but a static keeps one: what a round makes of these can outlive it. */
    static class Token {
        final String name;
        Token friend;

        Token(String name) {
            this.name = name;
        }

        void meet(Token other) {
            friend = other;
            other.friend = this;
        }
    }

    static Token remembered;

    static class Listed {
        Listed(Group group) {
            group.add("listed");
        }
    }

    static class Named extends Listed {
        final String name;

        Named(Group group, String name) {
            super(group);
            this.name = name;
        }
    }

    static int dropped(int rounds) {
        int total = 0;
        for (int i = 0; i < rounds; i++) {
            Group group = new Group();
            group.add("a" + i);
            group.add("b" + i);
            if (i % 3 == 1) {
                continue;
            }
            if (i == 7) {
                break;
            }
            total += group.add("c" + i).friend.visits;
        }
        return total;
    }

    static Node best(int rounds) {
        Node best = null;
        for (int i = 0; i < rounds; i++) {
            Node one = new Node("one" + i);
            Node two = new Node("two" + i);
            one.meet(two);
            if (best == null || i % 2 == 0) {
                best = two;
            }
        }
        return best;
    }

    static void header(Group group) {
        int count = 0;
        for (Node ignored : group.grow("grown")) {
            Node other = new Node("other");
            other.meet(new Node("another"));
            count += other.friend.visits;
        }
        System.out.println(count);
        for (Node node : group.nodes) {
            System.out.println(node.describe());
        }
    }

    static void statics(int rounds) {
        for (int i = 0; i < rounds; i++) {
            Token token = new Token("s" + i);
            token.meet(new Token("t" + i));
            if (i == 1) {
                remembered = token;
            }
        }
        System.out.println(remembered.name + " " + remembered.friend.name + " " + remembered.friend.friend.name);
    }

    static void condition(Group group) {
        int i = 0;
        while (group.add("cond" + i).visits < 2 && i < 4) {
            new Node("x").meet(new Node("y"));
            i++;
        }
        do {
            Node node = new Node("z" + i);
            node.meet(new Node("w"));
            i += node.visits;
        } while (group.add("again" + i).visits < 2 && i < 8);
        for (Node node : group.nodes) {
            System.out.println(node.describe());
        }
    }

    public static void main(String[] args) {
        System.out.println(dropped(10));
        System.out.println(best(6).describe() + " " + best(5).friend.describe());
        header(new Group());
        statics(4);
        condition(new Group());
        Group group = new Group();
        for (int i = 0; i < 3; i++) {
            Named named = new Named(group, "n" + i);
            System.out.println(named.name + " " + group.nodes.size());
        }
        for (int i = 0; i < 3; i++) {
            Group own = new Group();
            own.add("p").meet(own.add("q"));
            System.out.println(own.nodes.get(0).describe());
        }
        System.out.println(group.nodes.get(1).describe());
    }
}
