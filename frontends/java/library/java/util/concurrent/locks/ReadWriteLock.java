package library.java.util.concurrent.locks;

/** Two locks that the one thread there is never waits for. */
public class ReadWriteLock {
    private final Lock both = new Lock();

    public Lock readLock() {
        return both;
    }

    public Lock writeLock() {
        return both;
    }
}
