import java.util.ArrayList;
import java.util.List;

/** Calls and list operations whose receiver and arguments both do something that shows. */
public class ReceiverFirst {
    static class Tank {
        int level;

        Tank fill(int amount) {
            level += amount;
            return this;
        }
    }

    static class Plant {
        final Tank tank = new Tank();
        final List<Integer> readings = new ArrayList<>();
        final List<String> log = new ArrayList<>();
        int next = 1;

        int number() {
            log.add("number " + next);
            return next++;
        }

        Tank opened() {
            log.add("opened");
            next += 10;
            return tank;
        }

        List<Integer> read() {
            log.add("read");
            next *= 2;
            return readings;
        }

        int level() {
            return tank.level;
        }

        void run() {
            tank.fill(number());
            tank.fill(number() * 2);
            readings.add(number());
            readings.add(tank.fill(3).level + level());
            readings.set(readings.size() - 1, readings.get(0) + number());
            readings.add(level());
        }
    }

    static class Node {
        final String name;
        final List<Node> others = new ArrayList<>();

        Node(String name) {
            this.name = name;
        }

        Node with(String other) {
            Node node = new Node(other);
            node.others.add(this);
            others.add(node);
            return node;
        }

        void join(Node other) {
            System.out.println(name + " joins " + other.name + " with " + others.size() + " and " + other.others.size());
        }

        Node last() {
            return others.get(others.size() - 1);
        }
    }

    public static void main(String[] args) {
        Plant plant = new Plant();
        plant.run();
        System.out.println(plant.readings + " " + plant.log + " " + plant.tank.level + " " + plant.next);
        Node root = new Node("root");
        root.with("a").join(root.with("b"));
        root.with("c").join(root.last());
        root.last().join(root.with("d"));
        root.last().with("e").join(root.last().with("f"));
    }
}
