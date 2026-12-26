// One waits until all others are done: a gate that counts down, which only holds a number, and a table
// whose rows arrive in any order, with an object of its own to lock.
public class WaitsForAll {
    static class Gate {
        private int open;

        Gate(int parts) {
            open = parts;
        }

        synchronized void done() {
            open--;
            if (open == 0) {
                notifyAll();
            }
        }

        synchronized void await() throws InterruptedException {
            while (open > 0) {
                wait();
            }
        }
    }

    static class Table {
        private final Object lock = new Object();
        private final String[] rows;
        private int filled;

        Table(int size) {
            rows = new String[size];
        }

        void fill(int at, String row) {
            synchronized (lock) {
                rows[at] = row;
                filled++;
                lock.notifyAll();
            }
        }

        String row(int at) throws InterruptedException {
            synchronized (lock) {
                while (rows[at] == null) {
                    lock.wait();
                }
                return rows[at];
            }
        }

        int filled() {
            synchronized (lock) {
                return filled;
            }
        }
    }

    public static void main(String[] args) throws InterruptedException {
        int workers = 4;
        Gate gate = new Gate(workers);
        Table table = new Table(workers);
        Thread[] threads = new Thread[workers];
        for (int i = 0; i < workers; i++) {
            int at = i;
            threads[i] = new Thread(() -> {
                StringBuilder row = new StringBuilder("row " + at + ":");
                for (int n = 1; n <= 5; n++) {
                    row.append(' ').append(n * (at + 1));
                }
                table.fill(at, row.toString());
                gate.done();
            });
            threads[i].start();
        }
        System.out.println(table.row(workers - 1));
        gate.await();
        for (int i = 0; i < workers; i++) {
            System.out.println(table.row(i));
        }
        System.out.println(table.filled() + " filled");
        for (Thread t : threads) {
            t.join();
        }
    }
}
