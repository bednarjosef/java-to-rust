package library.java.util.concurrent.locks;

/** What threads wait at while they hold a lock. */
public final class Condition {
    public void await() throws InterruptedException {
        wait();
    }

    public void signal() {
        notify();
    }

    public void signalAll() {
        notifyAll();
    }
}
