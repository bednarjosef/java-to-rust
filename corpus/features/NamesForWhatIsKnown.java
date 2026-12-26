// What a function has a name for already, and what both ways of a choice begin with. Calls that
// always hand on the same, and comparisons of numbers by what the library calls their order.
public class NamesForWhatIsKnown {
    static class Node {
        int data;
        Node left;
        Node right;
        Node parent;

        Node(int data) {
            this.data = data;
        }
    }

    static Node root;

    static Node find(int value) {
        Node at = root;
        while (at != null) {
            if (value < at.data) {
                if (at.left == null) {
                    return at;
                }
                at = at.left;
            } else if (value > at.data) {
                if (at.right == null) {
                    return at;
                }
                at = at.right;
            } else {
                return at;
            }
        }
        return null;
    }

    static void put(int value) {
        Node made = new Node(value);
        if (root == null) {
            root = made;
            return;
        }
        Node under = find(value);
        if (value < under.data) {
            under.left = made;
            under.left.parent = under;
        } else {
            under.right = made;
            under.right.parent = under;
        }
    }

    static void drop(Node node, int value) {
        if (node.left == null && node.right == null) {
            if (node.parent == null) {
                root = null;
            } else if (node.parent.data < value) {
                node.parent.right = null;
            } else {
                node.parent.left = null;
            }
        } else if (node.parent.data < value) {
            node.parent.right = node.left;
        } else {
            node.parent.left = node.right;
        }
    }

    static void show(Node node, String before) {
        if (node == null) {
            return;
        }
        show(node.left, before);
        System.out.println(before + node.data + " under " + (node.parent == null ? "-" : "" + node.parent.data));
        show(node.right, before);
    }

    static boolean same(double a, double b) {
        return Double.compare(a, b) == 0;
    }

    static boolean near(double a, double b, double by) {
        return Double.compare(a, b) < 0 || Math.abs(a - b) <= by;
    }

    static int order(double a, double b) {
        return Double.compare(a, b);
    }

    static String sides(int width, int height) {
        String text;
        if (width > height) {
            int area = width * height;
            text = "wide " + area + " " + (width - height);
        } else {
            int area = width * height;
            text = "high " + area + " " + (height - width);
        }
        return text;
    }

    public static void main(String[] args) {
        for (int value : new int[] {5, 2, 8, 1, 9, 3}) {
            put(value);
        }
        show(root, "  ");
        drop(find(1), 1);
        drop(find(8), 8);
        show(root, "  ");
        System.out.println(same(1.5, 3 / 2.0) + " " + same(0.0, -0.0) + " " + same(0.0 / 0, Double.NaN));
        System.out.println(near(1, 2, 0) + " " + near(2, 1, 1) + " " + near(2, 1, 0.5) + " " + order(2, 1));
        System.out.println(sides(4, 3) + ", " + sides(3, 5));
    }
}
