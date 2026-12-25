import java.util.*;

/** A cache that forgets what was not asked for the longest: a map over a doubly linked list. */
public class LruOfNodes {
    static class LruCache<K, V> {
        private class Node {
            K key;
            V value;
            Node prev, next;

            Node(K key, V value) {
                this.key = key;
                this.value = value;
            }
        }

        private final int capacity;
        private final Map<K, Node> index = new HashMap<>();
        private final Node head = new Node(null, null);
        private final Node tail = new Node(null, null);
        private int hits, misses;

        LruCache(int capacity) {
            this.capacity = capacity;
            head.next = tail;
            tail.prev = head;
        }

        V get(K key) {
            Node node = index.get(key);
            if (node == null) {
                misses++;
                return null;
            }
            hits++;
            unlink(node);
            pushFront(node);
            return node.value;
        }

        void put(K key, V value) {
            Node node = index.get(key);
            if (node != null) {
                node.value = value;
                unlink(node);
                pushFront(node);
                return;
            }
            if (index.size() == capacity) {
                Node oldest = tail.prev;
                unlink(oldest);
                index.remove(oldest.key);
            }
            Node fresh = new Node(key, value);
            index.put(key, fresh);
            pushFront(fresh);
        }

        private void unlink(Node node) {
            node.prev.next = node.next;
            node.next.prev = node.prev;
        }

        private void pushFront(Node node) {
            node.next = head.next;
            node.prev = head;
            head.next.prev = node;
            head.next = node;
        }

        List<K> keys() {
            List<K> out = new ArrayList<>();
            for (Node n = head.next; n != tail; n = n.next) {
                out.add(n.key);
            }
            return out;
        }
    }

    public static void main(String[] args) {
        LruCache<Integer, String> cache = new LruCache<>(3);
        cache.put(1, "one");
        cache.put(2, "two");
        cache.put(3, "three");
        System.out.println(cache.get(1));
        cache.put(4, "four");
        System.out.println(cache.get(2));
        cache.put(3, "THREE");
        System.out.println(cache.keys());
        System.out.println(cache.hits + " hits, " + cache.misses + " misses");
        long seed = 42;
        LruCache<Integer, String> big = new LruCache<>(100);
        for (int i = 0; i < 100_000; i++) {
            seed = (seed * 1103515245L + 12345) & 0x7fffffffL;
            int key = (int) (seed >> 8) % 250;
            if (big.get(key) == null) {
                big.put(key, "v" + key);
            }
        }
        System.out.println(big.hits + " hits, " + big.misses + " misses, " + big.keys().size());
    }
}
