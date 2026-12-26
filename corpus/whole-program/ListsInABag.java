import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;
import java.util.NoSuchElementException;

/** A list that is put into a bag, and changed there by the name that it had before. */
public class ListsInABag {
    static class Bag<E> implements Iterable<E> {
        private Node<E> first;
        private int size;

        static final class Node<E> {
            E content;
            Node<E> next;
        }

        void add(E item) {
            Node<E> node = new Node<>();
            node.content = item;
            node.next = first;
            first = node;
            size++;
        }

        boolean contains(E item) {
            for (E each : this) {
                if (each.equals(item)) {
                    return true;
                }
            }
            return false;
        }

        @Override
        public Iterator<E> iterator() {
            return new Walk<>(first);
        }

        static class Walk<E> implements Iterator<E> {
            private Node<E> node;

            Walk(Node<E> first) {
                node = first;
            }

            @Override
            public boolean hasNext() {
                return node != null;
            }

            @Override
            public E next() {
                if (!hasNext()) {
                    throw new NoSuchElementException("nothing is left");
                }
                E content = node.content;
                node = node.next;
                return content;
            }
        }
    }

    public static void main(String[] args) {
        Bag<String> words = new Bag<>();
        words.add("a");
        words.add("b");
        System.out.println(words.contains("a") + " " + words.contains("c") + " " + words.size);
        Bag<List<String>> lists = new Bag<>();
        List<String> one = new ArrayList<>(List.of("x"));
        lists.add(one);
        one.add("y");
        lists.add(List.of("z"));
        for (List<String> list : lists) {
            System.out.println(list);
        }
        System.out.println(lists.contains(List.of("x", "y")) + " " + lists.contains(List.of("x")));
    }
}
