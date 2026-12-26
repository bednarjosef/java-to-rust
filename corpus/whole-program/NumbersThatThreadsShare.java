import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.*;

// Atomic numbers that several threads change: locals, fields of objects that the threads share, statics.
public class NumbersThatThreadsShare {
    private static final AtomicInteger NEXT = new AtomicInteger(1);
    private static final AtomicLong TOTAL = new AtomicLong();

    static class Stats {
        private final AtomicInteger hits = new AtomicInteger();
        private final AtomicInteger most = new AtomicInteger(-1);
        private final String name;

        Stats(String name) {
            this.name = name;
        }

        void hit(int size) {
            hits.incrementAndGet();
            most.accumulateAndGet(size, Math::max);
        }

        @Override
        public String toString() {
            return name + ": " + hits + " hits, at most " + most.get();
        }
    }

    static class Worker implements Runnable {
        private final AtomicInteger left;
        private final Stats stats;
        private int done;

        Worker(AtomicInteger left, Stats stats) {
            this.left = left;
            this.stats = stats;
        }

        @Override
        public void run() {
            int n;
            while ((n = left.getAndDecrement()) > 0) {
                stats.hit(n % 17);
                done++;
                TOTAL.addAndGet(n);
            }
        }
    }

    static int nextId() {
        return NEXT.getAndIncrement();
    }

    public static void main(String[] args) throws Exception {
        AtomicInteger left = new AtomicInteger(100);
        Stats stats = new Stats("work");
        List<Worker> workers = new ArrayList<>();
        List<Thread> threads = new ArrayList<>();
        for (int i = 0; i < 3; i++) {
            Worker w = new Worker(left, stats);
            workers.add(w);
            Thread t = new Thread(w);
            threads.add(t);
            t.start();
        }
        for (Thread t : threads) {
            t.join();
        }
        int done = 0;
        for (Worker w : workers) {
            done += w.done;
        }
        System.out.println(stats + ", " + done + " done, " + left.get() + " left, " + TOTAL.get());
        System.out.println(nextId() + " " + nextId() + " " + NEXT);
        AtomicInteger sum = new AtomicInteger();
        ExecutorService pool = Executors.newFixedThreadPool(4);
        for (int i = 0; i < 10; i++) {
            final int n = i;
            pool.submit(() -> {
                sum.addAndGet(n * 10);
            });
        }
        pool.shutdown();
        pool.awaitTermination(1, TimeUnit.MINUTES);
        System.out.println(sum.get() + " " + sum.updateAndGet(n -> n / 2) + " " + sum.getAndSet(7) + " " + sum);
        AtomicBoolean once = new AtomicBoolean();
        System.out.println(once.compareAndSet(false, true) + " " + once.compareAndSet(false, true) + " " + once.get());
    }
}
