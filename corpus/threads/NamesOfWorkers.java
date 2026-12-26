import java.util.Map;
import java.util.TreeMap;

// Threads that ask what they are called: named where they are made, by a loop, or not at all.
public class NamesOfWorkers {
    static final Map<String, Integer> DONE = new TreeMap<>();

    static synchronized void done(int amount) {
        DONE.merge(Thread.currentThread().getName(), amount, Integer::sum);
    }

    static int sum(int to) {
        int sum = 0;
        for (int i = 1; i <= to; i++) {
            sum += i;
        }
        return sum;
    }

    static class Report implements Runnable {
        private final int size;

        Report(int size) {
            this.size = size;
        }

        @Override
        public void run() {
            done(sum(size));
        }
    }

    public static void main(String[] args) throws InterruptedException {
        System.out.println(Thread.currentThread().getName());
        Thread reader = new Thread(() -> done(sum(4)), "reader");
        Thread writer = new Thread(new Report(5), "writer");
        reader.start();
        writer.start();
        reader.join();
        writer.join();
        System.out.println(DONE);
        String kind = args.length > 0 ? args[0] : "worker";
        Thread[] workers = new Thread[3];
        for (int i = 0; i < workers.length; i++) {
            int size = i + 6;
            workers[i] = new Thread(() -> done(sum(size)), kind + "-" + i);
            workers[i].start();
        }
        for (Thread worker : workers) {
            worker.join();
        }
        Thread first = new Thread(() -> done(1));
        Thread second = new Thread(() -> {
            done(2);
            System.out.println("in " + Thread.currentThread().getName());
        });
        first.start();
        second.start();
        first.join();
        second.join();
        System.out.println(DONE);
    }
}
