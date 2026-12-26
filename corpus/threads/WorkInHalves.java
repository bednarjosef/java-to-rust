import java.util.concurrent.ForkJoinPool;
import java.util.concurrent.RecursiveAction;
import java.util.concurrent.RecursiveTask;
import java.util.concurrent.atomic.AtomicInteger;

/** Work that splits itself into two halves, of which another thread can take one. */
public class WorkInHalves {
    static class Sum extends RecursiveTask<Long> {
        private static final int FEW = 50;
        private final int[] values;
        private final int from;
        private final int to;

        Sum(int[] values, int from, int to) {
            this.values = values;
            this.from = from;
            this.to = to;
        }

        @Override
        protected Long compute() {
            if (to - from <= FEW) {
                long sum = 0;
                for (int i = from; i < to; i++) {
                    sum += values[i];
                }
                return sum;
            }
            int middle = (from + to) / 2;
            Sum left = new Sum(values, from, middle);
            Sum right = new Sum(values, middle, to);
            left.fork();
            long r = right.compute();
            return left.join() + r;
        }
    }

    static class Fibonacci extends RecursiveTask<Integer> {
        private final int n;

        Fibonacci(int n) {
            this.n = n;
        }

        @Override
        protected Integer compute() {
            if (n < 2) {
                return n;
            }
            Fibonacci one = new Fibonacci(n - 1);
            Fibonacci two = new Fibonacci(n - 2);
            invokeAll(one, two);
            return one.join() + two.join();
        }
    }

    static class Count extends RecursiveAction {
        private final int from;
        private final int to;
        private final AtomicInteger found;

        Count(int from, int to, AtomicInteger found) {
            this.from = from;
            this.to = to;
            this.found = found;
        }

        private static boolean isPrime(int n) {
            for (int d = 2; d * d <= n; d++) {
                if (n % d == 0) {
                    return false;
                }
            }
            return n > 1;
        }

        @Override
        protected void compute() {
            if (to - from < 20) {
                for (int n = from; n < to; n++) {
                    if (isPrime(n)) {
                        found.incrementAndGet();
                    }
                }
                return;
            }
            int middle = from + (to - from) / 2;
            invokeAll(new Count(from, middle, found), new Count(middle, to, found));
        }
    }

    public static void main(String[] args) {
        int[] values = new int[1000];
        for (int i = 0; i < values.length; i++) {
            values[i] = i * 7 % 31;
        }
        ForkJoinPool pool = new ForkJoinPool();
        System.out.println(pool.invoke(new Sum(values, 0, values.length)));
        System.out.println(pool.invoke(new Fibonacci(15)));
        AtomicInteger primes = new AtomicInteger();
        pool.invoke(new Count(0, 500, primes));
        System.out.println(primes.get());
        pool.shutdown();
    }
}
