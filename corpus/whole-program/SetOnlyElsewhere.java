import java.util.*;
import java.util.stream.Stream;

public class SetOnlyElsewhere {
    /** A bag that gives back what it is asked to forget. */
    static class Bag extends AbstractCollection<String> {
        private final List<String> items = new ArrayList<>();

        @Override public boolean add(String s) {
            return !items.contains(s) && items.add(s);
        }

        @Override public Iterator<String> iterator() {
            return items.iterator();
        }

        @Override public int size() {
            return items.size();
        }

        Stream<String> without(String start) {
            List<String> gone = new ArrayList<>();
            for (String s : this) {
                if (s.startsWith(start)) gone.add(s);
            }
            items.removeAll(gone);
            return gone.stream();
        }
    }

    /** Numbers that are counted as somebody walks over them. */
    static class Walked extends AbstractCollection<Integer> {
        private final Desk desk;

        Walked(Desk desk) {
            this.desk = desk;
        }

        @Override public Iterator<Integer> iterator() {
            return new Iterator<>() {
                private int at;

                @Override public boolean hasNext() {
                    return at < 3;
                }

                @Override public Integer next() {
                    desk.empty();
                    return ++at;
                }
            };
        }

        @Override public int size() {
            return 3;
        }
    }

    static class Desk {
        private Bag bag = new Bag();
        private int emptied;

        void empty() {
            emptied++;
            bag = new Bag();
        }

        void put(String... all) {
            for (String s : all) bag.add(s);
        }

        void mark(String start) {
            bag.without(start).map(s -> s + "!").forEach(bag::add);
        }

        @Override public String toString() {
            return String.join(",", bag) + " " + emptied;
        }
    }

    public static void main(String[] args) {
        Desk desk = new Desk();
        desk.put("ant", "bee", "ape", "cat", "bee");
        desk.mark("a");
        System.out.println(desk);
        int sum = 0;
        for (int n : new Walked(desk)) sum += n;
        desk.put("dog", "cow");
        desk.mark("c");
        System.out.println(desk + " " + sum + " " + desk.bag.contains("cow!") + desk.bag.contains("cow"));
    }
}
