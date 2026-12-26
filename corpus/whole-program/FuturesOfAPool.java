import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.Callable;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;

/** Work that is given to a pool of threads, and what it gives. */
public class FuturesOfAPool {
    static boolean isPrime(int n) {
        for (int i = 2; i * i <= n; i++) {
            if (n % i == 0) {
                return false;
            }
        }
        return n > 1;
    }

    static int primes(int from, int to) {
        int count = 0;
        for (int n = from; n < to; n++) {
            if (isPrime(n)) {
                count++;
            }
        }
        return count;
    }

    static int primesBelow(int limit, int parts) throws InterruptedException, ExecutionException {
        ExecutorService pool = Executors.newFixedThreadPool(parts);
        List<Future<Integer>> counts = new ArrayList<>();
        int size = limit / parts;
        for (int i = 0; i < parts; i++) {
            int from = i * size;
            counts.add(pool.submit(() -> primes(from, from + size)));
        }
        pool.shutdown();
        int total = 0;
        for (Future<Integer> count : counts) {
            total += count.get();
        }
        return total;
    }

    public static void main(String[] args) throws Exception {
        System.out.println(primesBelow(1000, 4) + " " + primesBelow(600, 3));

        ExecutorService pool = Executors.newFixedThreadPool(2);
        Future<String> word = pool.submit(() -> "word".repeat(2));
        Future<Integer> number = pool.submit(() -> primes(0, 50));
        System.out.println(word.get() + " " + number.get());

        List<Callable<Integer>> tasks = new ArrayList<>();
        for (int i = 1; i <= 3; i++) {
            int n = i * 10;
            tasks.add(() -> primes(0, n));
        }
        int sum = 0;
        for (Future<Integer> f : pool.invokeAll(tasks)) {
            sum += f.get();
        }
        System.out.println(sum);

        int[] squares = new int[3];
        pool.execute(() -> {
            for (int i = 0; i < squares.length; i++) {
                squares[i] = i * i;
            }
        });
        pool.shutdown();
        if (!pool.awaitTermination(1, TimeUnit.MINUTES)) {
            System.out.println("too slow");
        }
        System.out.println(squares[0] + " " + squares[1] + " " + squares[2]);
    }
}
