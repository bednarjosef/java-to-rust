/** Hash tables whose rows are chains of nodes that never change. */
public class ChainsInTables {
    static final class Node<K, V> {
        final K key;
        final V value;
        final Node<K, V> next;

        Node(K key, V value, Node<K, V> next) {
            this.key = key;
            this.value = value;
            this.next = next;
        }
    }

    static final class Table<K, V> {
        private final Node<K, V>[] rows;
        final int size;

        @SuppressWarnings("unchecked")
        Table() {
            this((Node<K, V>[]) new Node[4], 0);
        }

        private Table(Node<K, V>[] rows, int size) {
            this.rows = rows;
            this.size = size;
        }

        /** A table with one more entry: this one stays as it is. */
        Table<K, V> with(K key, V value) {
            Node<K, V>[] more = rows.clone();
            int row = (key.hashCode() & Integer.MAX_VALUE) % rows.length;
            more[row] = new Node<>(key, value, more[row]);
            return new Table<>(more, size + 1);
        }

        V get(K key) {
            Node<K, V> node = rows[(key.hashCode() & Integer.MAX_VALUE) % rows.length];
            while (node != null) {
                if (key.equals(node.key)) {
                    return node.value;
                }
                node = node.next;
            }
            return null;
        }
    }

    public static void main(String[] args) {
        Table<String, Integer> none = new Table<>();
        Table<String, Integer> one = none.with("a", 1);
        Table<String, Integer> three = one.with("e", 2).with("i", 3);
        System.out.println(none.size + " " + one.size + " " + three.size);
        System.out.println(none.get("a") + " " + one.get("a") + " " + one.get("i"));
        System.out.println(three.get("a") + " " + three.get("e") + " " + three.get("i") + " " + three.get("m"));
        Table<Character, String> texts = new Table<Character, String>().with('x', "ten").with('v', "five");
        System.out.println(texts.get('x') + texts.get('v') + texts.get('i'));
    }
}
