import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Deque;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.concurrent.locks.Lock;
import java.util.concurrent.locks.ReentrantLock;

/** What several threads change is behind a lock: a local, an object, the fields of an object, a static. */
public class ThreadsThatTakeTurns {
    static class Tally {
        private final Map<String, Integer> counts = new TreeMap<>();
        private int total;

        synchronized void add(String word) {
            counts.merge(word, 1, Integer::sum);
            total++;
        }
    }

    static class Reader extends Thread {
        private final Tally tally;
        private final String text;
        private int words;

        Reader(Tally tally, String text) {
            this.tally = tally;
            this.text = text;
        }

        @Override
        public void run() {
            for (String word : text.split(" ")) {
                tally.add(word);
                words++;
            }
        }
    }

    static class Account {
        private final Lock lock = new ReentrantLock();
        private long balance;

        Account(long balance) {
            this.balance = balance;
        }

        void deposit(long amount) {
            lock.lock();
            try {
                balance += amount;
            } finally {
                lock.unlock();
            }
        }

        boolean withdraw(long amount) {
            lock.lock();
            try {
                if (balance < amount) {
                    return false;
                }
                balance -= amount;
                return true;
            } finally {
                lock.unlock();
            }
        }
    }

    static class Journal {
        private final Map<String, Integer> totals = new HashMap<>();
        private final List<String> lines = new ArrayList<>();
        private int entries;

        synchronized void record(String name, int amount) {
            totals.put(name, totals.getOrDefault(name, 0) + amount);
            entries++;
        }

        void write(int writers) throws InterruptedException {
            List<Thread> threads = new ArrayList<>();
            for (int i = 0; i < writers; i++) {
                final int id = i;
                Thread t = new Thread(() -> {
                    record("all", id);
                    synchronized (lines) {
                        lines.add("writer " + id);
                    }
                });
                threads.add(t);
                t.start();
            }
            for (Thread t : threads) {
                t.join();
            }
        }
    }

    private static final Object LOCK = new Object();
    private static final List<Integer> SEEN = new ArrayList<>();
    private static int steps = 0;

    private static synchronized void step() {
        steps++;
    }

    private static void walk(int id) {
        for (int i = 0; i < 3; i++) {
            step();
            synchronized (LOCK) {
                SEEN.add(id * 10 + i);
            }
        }
    }

    private static void words() throws InterruptedException {
        Tally tally = new Tally();
        List<Reader> readers = new ArrayList<>();
        for (String text : List.of("a b a", "b c", "a c c")) {
            readers.add(new Reader(tally, text));
        }
        for (Reader r : readers) {
            r.start();
        }
        int words = 0;
        for (Reader r : readers) {
            r.join();
            words += r.words;
        }
        System.out.println(words + " " + tally.total + " " + tally.counts);
    }

    private static void queue() throws InterruptedException {
        Object lock = new Object();
        Deque<Integer> work = new ArrayDeque<>();
        for (int i = 1; i <= 20; i++) {
            work.add(i);
        }
        List<String> done = new ArrayList<>();
        long[] sum = {0};
        Thread[] threads = new Thread[3];
        for (int t = 0; t < threads.length; t++) {
            threads[t] = new Thread(() -> {
                while (true) {
                    int next;
                    synchronized (lock) {
                        if (work.isEmpty()) {
                            break;
                        }
                        next = work.poll();
                    }
                    long square = (long) next * next;
                    synchronized (lock) {
                        sum[0] += square;
                        done.add(next + ":" + square);
                    }
                }
            });
            threads[t].start();
        }
        for (Thread t : threads) {
            t.join();
        }
        Collections.sort(done);
        System.out.println(sum[0] + " " + done.size() + " " + done);
    }

    private static void account() throws InterruptedException {
        Account account = new Account(100);
        Thread in = new Thread(() -> {
            for (int i = 0; i < 100; i++) {
                account.deposit(5);
            }
        });
        Thread out = new Thread(() -> {
            int taken = 0;
            while (taken < 50) {
                if (account.withdraw(3)) {
                    taken++;
                }
            }
        });
        in.start();
        out.start();
        in.join();
        out.join();
        System.out.println(account.balance);
    }

    private static int squares(int from, int to) {
        int sum = 0;
        for (int i = from; i < to; i++) {
            sum += i * i;
        }
        return sum;
    }

    private static void parts() throws InterruptedException {
        int[] sums = new int[4];
        Thread[] threads = new Thread[sums.length];
        for (int i = 0; i < sums.length; i++) {
            final int part = i;
            threads[i] = new Thread(() -> sums[part] = squares(part * 10, (part + 1) * 10));
            threads[i].start();
        }
        int all = 0;
        for (int i = 0; i < threads.length; i++) {
            threads[i].join();
            all += sums[i];
        }
        System.out.println(all + " " + squares(0, 40));
    }

    public static void main(String[] args) throws InterruptedException {
        words();
        queue();
        account();
        Journal journal = new Journal();
        journal.write(5);
        Collections.sort(journal.lines);
        System.out.println(journal.totals + " " + journal.entries + " " + journal.lines);
        Thread a = new Thread(() -> walk(1));
        Thread b = new Thread(() -> walk(2));
        a.start();
        b.start();
        a.join();
        b.join();
        Collections.sort(SEEN);
        System.out.println(steps + " " + SEEN);
        parts();
    }
}
