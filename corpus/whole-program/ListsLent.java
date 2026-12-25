import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/** An index that has only so many lists to lend, and what says that there was none. */
public class ListsLent {
    static final class Index {
        private final List<int[]> points = new ArrayList<>();
        private int free = 3;

        void add(int x, int y) {
            points.add(new int[] {x, y});
        }

        List<int[]> query(int x, int radius) {
            if (free <= 0) {
                return null;
            }
            free--;
            List<int[]> found = new ArrayList<>();
            for (int[] point : points) {
                if (Math.abs(point[0] - x) <= radius) {
                    found.add(point);
                }
            }
            return found;
        }

        void release(List<int[]> found) {
            if (found != null) {
                free++;
            }
        }
    }

    static final class Neighbours {
        private final Index index;
        private final List<int[]> none = List.of();

        Neighbours(Index index) {
            this.index = index;
        }

        List<int[]> near(int x) {
            List<int[]> found = index.query(x, 10);
            return found == null ? none : found;
        }

        void release(List<int[]> found) {
            if (found != none) {
                index.release(found);
            }
        }
    }

    /** A shelf that has no room before the first book is put on it, and then grows. */
    static final class Shelf {
        private static final int[] NO_ROOM = {};

        private int[] books = NO_ROOM;
        private int count;
        private int made;

        void put(int book) {
            if (books == NO_ROOM) {
                books = new int[2];
                made++;
            } else if (count == books.length) {
                books = Arrays.copyOf(books, 2 * count);
            }
            books[count++] = book;
        }

        int room() {
            return books.length;
        }

        void clear() {
            books = NO_ROOM;
            count = 0;
        }
    }

    static int highest(List<int[]> points) {
        int highest = -1;
        for (int[] point : points) {
            highest = Math.max(highest, point[1]);
        }
        return highest;
    }

    public static void main(String[] args) {
        Index index = new Index();
        index.add(5, 1);
        index.add(12, 2);
        index.add(80, 3);
        Neighbours neighbours = new Neighbours(index);
        for (int round = 0; round < 6; round++) {
            int sum = 0;
            for (int x : new int[] {0, 40, 75}) {
                List<int[]> near = neighbours.near(x);
                for (int[] point : near) {
                    sum += point[1];
                }
                neighbours.release(near);
            }
            System.out.println(round + ": " + sum + ", " + index.free + " free");
        }
        int[] sizes = new int[5];
        for (int i = 0; i < 5; i++) {
            List<int[]> near = neighbours.near(i * 20);
            sizes[i] = near.size() + highest(near);
            if (near == neighbours.none) {
                System.out.println("none to lend for " + i);
                break;
            }
            if (i > 2) {
                neighbours.release(near);
            }
        }
        System.out.println(Arrays.toString(sizes));
        System.out.println(index.free + " free");
        Shelf shelf = new Shelf();
        System.out.print("room " + shelf.room());
        for (int round = 0; round < 2; round++) {
            for (int book = 1; book <= 3; book++) {
                shelf.put(book * 10);
                System.out.print(", " + shelf.room() + " for " + shelf.books[book - 1]);
            }
            shelf.clear();
        }
        System.out.println(", " + shelf.room() + ", made " + shelf.made);
    }
}
