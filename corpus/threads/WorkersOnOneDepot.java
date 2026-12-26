import java.util.ArrayList;
import java.util.List;

// Several threads of a loop that all work on the same objects, which know each other.
public class WorkersOnOneDepot {
    static class Shelf {
        final int number;
        final Depot depot;
        int boxes;

        Shelf(int number, Depot depot) {
            this.number = number;
            this.depot = depot;
        }

        void put(int more) {
            synchronized (depot) {
                boxes += more;
                depot.total += more;
            }
        }
    }

    static class Depot {
        final List<Shelf> shelves = new ArrayList<>();
        long total;

        Shelf add() {
            Shelf shelf = new Shelf(shelves.size(), this);
            shelves.add(shelf);
            return shelf;
        }
    }

    public static void main(String[] args) throws InterruptedException {
        Depot depot = new Depot();
        Shelf first = depot.add();
        Shelf second = depot.add();
        List<Thread> threads = new ArrayList<>();
        for (int i = 1; i <= 4; i++) {
            int size = i;
            Thread t = new Thread(() -> {
                for (int n = 0; n < 500; n++) {
                    (n % 2 == 0 ? first : second).put(size);
                }
            });
            threads.add(t);
            t.start();
        }
        for (Thread t : threads) {
            t.join();
        }
        System.out.println(depot.total + " " + first.boxes + " " + second.boxes);
        for (Shelf shelf : depot.shelves) {
            System.out.println(shelf.number + ": " + shelf.boxes + " of " + shelf.depot.total);
        }
    }
}
