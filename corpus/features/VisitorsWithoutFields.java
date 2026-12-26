/** Visitors that hold nothing: each of them is no more than what it does with the nodes. */
public class VisitorsWithoutFields {
    interface Visitor<R> {
        R number(int value);

        R sum(Node left, Node right);

        R product(Node left, Node right);
    }

    interface Node {
        <R> R accept(Visitor<R> visitor);
    }

    static class Number implements Node {
        private final int value;

        Number(int value) {
            this.value = value;
        }

        @Override
        public <R> R accept(Visitor<R> visitor) {
            return visitor.number(value);
        }
    }

    static class Sum implements Node {
        private final Node left;
        private final Node right;

        Sum(Node left, Node right) {
            this.left = left;
            this.right = right;
        }

        @Override
        public <R> R accept(Visitor<R> visitor) {
            return visitor.sum(left, right);
        }
    }

    static class Product implements Node {
        private final Node left;
        private final Node right;

        Product(Node left, Node right) {
            this.left = left;
            this.right = right;
        }

        @Override
        public <R> R accept(Visitor<R> visitor) {
            return visitor.product(left, right);
        }
    }

    static class ValueVisitor implements Visitor<Integer> {
        @Override
        public Integer number(int value) {
            return value;
        }

        @Override
        public Integer sum(Node left, Node right) {
            return left.accept(this) + right.accept(this);
        }

        @Override
        public Integer product(Node left, Node right) {
            return left.accept(this) * right.accept(this);
        }
    }

    static class TextVisitor implements Visitor<String> {
        @Override
        public String number(int value) {
            return value < 0 ? "(" + value + ")" : String.valueOf(value);
        }

        @Override
        public String sum(Node left, Node right) {
            return "(" + left.accept(this) + " + " + right.accept(this) + ")";
        }

        @Override
        public String product(Node left, Node right) {
            return left.accept(this) + " * " + right.accept(this);
        }
    }

    /** One that does hold something, and stays an object. */
    static class LargerThan implements Visitor<Integer> {
        private final int limit;

        LargerThan(int limit) {
            this.limit = limit;
        }

        @Override
        public Integer number(int value) {
            return value > limit ? 1 : 0;
        }

        @Override
        public Integer sum(Node left, Node right) {
            return left.accept(this) + right.accept(this);
        }

        @Override
        public Integer product(Node left, Node right) {
            return left.accept(this) + right.accept(this);
        }
    }

    static void show(Node node, TextVisitor text, ValueVisitor value) {
        System.out.println(node.accept(text) + " = " + node.accept(value));
    }

    public static void main(String[] args) {
        Node small = new Sum(new Number(3), new Number(-4));
        Node large = new Product(small, new Sum(new Number(5), new Product(new Number(6), new Number(7))));
        TextVisitor text = new TextVisitor();
        show(small, text, new ValueVisitor());
        show(large, text, new ValueVisitor());
        for (int limit = 0; limit < 8; limit += 3) {
            System.out.println(large.accept(new LargerThan(limit)) + " are larger than " + limit);
        }
    }
}
