import java.util.ArrayList;
import java.util.List;

/** Threads that the method that starts them waits for. */
public class ThreadsThatAreJoined {
    /** Work that is a thread, and has what it found. */
    static class Summer extends Thread {
        private final int[] numbers;
        private final int from;
        private final int to;
        long sum;

        Summer(int[] numbers, int from, int to) {
            this.numbers = numbers;
            this.from = from;
            this.to = to;
        }

        @Override
        public void run() {
            for (int i = from; i < to; i++) {
                sum += (long) numbers[i] * numbers[i];
            }
        }
    }

    /** Work that a thread is given. */
    static class Longest implements Runnable {
        private final String[] words;
        private String found = "";

        Longest(String[] words) {
            this.words = words;
        }

        public void run() {
            for (String word : words) {
                if (word.length() > found.length()) {
                    found = word;
                }
            }
        }

        String found() {
            return found;
        }
    }

    static int steps(long n) {
        int steps = 0;
        while (n != 1) {
            n = n % 2 == 0 ? n / 2 : 3 * n + 1;
            steps++;
        }
        return steps;
    }

    static long sumOfSquares(int[] numbers, int parts) throws InterruptedException {
        Summer[] summers = new Summer[parts];
        for (int i = 0; i < parts; i++) {
            summers[i] = new Summer(numbers, i * numbers.length / parts, (i + 1) * numbers.length / parts);
            summers[i].start();
        }
        long total = 0;
        for (Summer s : summers) {
            s.join();
            total += s.sum;
        }
        return total;
    }

    public static void main(String[] args) throws InterruptedException {
        int[] numbers = new int[1000];
        for (int i = 0; i < numbers.length; i++) {
            numbers[i] = i % 37;
        }
        System.out.println(sumOfSquares(numbers, 4) + " " + sumOfSquares(numbers, 3));

        Longest longest = new Longest("the quick brown fox jumped over it".split(" "));
        Thread reader = new Thread(longest);
        reader.start();
        try {
            reader.join();
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
        System.out.println(longest.found());

        int[] most = new int[1];
        long[] at = new long[1];
        Thread seeker = new Thread(() -> {
            for (long n = 1; n < 1000; n++) {
                int s = steps(n);
                if (s > most[0]) {
                    most[0] = s;
                    at[0] = n;
                }
            }
        });
        seeker.start();
        int mine = steps(27);
        seeker.join();
        System.out.println(most[0] + " steps from " + at[0] + ", " + mine + " from 27");

        List<Summer> all = new ArrayList<>();
        for (int n = 100; n <= 300; n += 100) {
            Summer s = new Summer(numbers, 0, n);
            all.add(s);
            s.start();
        }
        for (Summer s : all) {
            s.join();
        }
        for (Summer s : all) {
            System.out.println(s.sum);
        }
    }
}
