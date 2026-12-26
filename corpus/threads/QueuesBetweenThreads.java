import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.Semaphore;

// What the library has for threads that wait for one another: queues, a count, and permits.
public class QueuesBetweenThreads {
    static class Squares implements Runnable {
        private final BlockingQueue<Integer> numbers;
        private final LinkedBlockingQueue<Long> squares;
        private final CountDownLatch done;

        Squares(BlockingQueue<Integer> numbers, LinkedBlockingQueue<Long> squares, CountDownLatch done) {
            this.numbers = numbers;
            this.squares = squares;
            this.done = done;
        }

        @Override
        public void run() {
            try {
                while (true) {
                    int n = numbers.take();
                    if (n < 0) {
                        break;
                    }
                    squares.add((long) n * n);
                }
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
            done.countDown();
        }
    }

    public static void main(String[] args) throws InterruptedException {
        BlockingQueue<Integer> numbers = new ArrayBlockingQueue<>(4);
        LinkedBlockingQueue<Long> squares = new LinkedBlockingQueue<>();
        int workers = 3;
        CountDownLatch done = new CountDownLatch(workers);
        List<Thread> threads = new ArrayList<>();
        for (int i = 0; i < workers; i++) {
            Thread worker = new Thread(new Squares(numbers, squares, done));
            worker.start();
            threads.add(worker);
        }
        for (int n = 1; n <= 100; n++) {
            numbers.put(n);
        }
        for (int i = 0; i < workers; i++) {
            numbers.put(-1);
        }
        done.await();
        long sum = 0;
        int count = squares.size();
        while (!squares.isEmpty()) {
            sum += squares.take();
        }
        System.out.println(count + " squares, " + sum + " in all, " + numbers.size() + " left");
        for (Thread t : threads) {
            t.join();
        }
        Semaphore permits = new Semaphore(2);
        permits.acquire();
        System.out.println(permits.tryAcquire() + " " + permits.tryAcquire() + " " + permits.availablePermits());
        permits.release();
        System.out.println(permits.tryAcquire());
    }
}
