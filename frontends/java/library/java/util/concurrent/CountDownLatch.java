package library.java.util.concurrent;

/** A number that threads count down, and others wait until it is 0. */
public class CountDownLatch {
    private long count;

    public CountDownLatch(int count) {
        this.count = count;
    }

    public synchronized void countDown() {
        if (count > 0) {
            count--;
            if (count == 0) {
                notifyAll();
            }
        }
    }

    public synchronized void await() throws InterruptedException {
        while (count > 0) {
            wait();
        }
    }

    public synchronized long getCount() {
        return count;
    }
}
