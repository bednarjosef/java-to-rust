package library.java.util.concurrent;

/** So many permits: who wants one waits until one is there. */
public class Semaphore {
    private int permits;

    public Semaphore(int permits) {
        this.permits = permits;
    }

    public Semaphore(int permits, boolean fair) {
        this.permits = permits;
    }

    public synchronized void acquire() throws InterruptedException {
        while (permits <= 0) {
            wait();
        }
        permits--;
    }

    public synchronized void acquire(int wanted) throws InterruptedException {
        while (permits < wanted) {
            wait();
        }
        permits -= wanted;
    }

    public synchronized boolean tryAcquire() {
        if (permits <= 0) {
            return false;
        }
        permits--;
        return true;
    }

    public synchronized void release() {
        permits++;
        notifyAll();
    }

    public synchronized void release(int more) {
        permits += more;
        notifyAll();
    }

    public synchronized int availablePermits() {
        return permits;
    }
}
