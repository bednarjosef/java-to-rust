package library.java.util.concurrent.locks;

/** Two locks that the one thread there is never waits for. */
public class ReentrantReadWriteLock extends ReadWriteLock {
    public ReentrantReadWriteLock() {
    }

    public ReentrantReadWriteLock(boolean fair) {
    }
}
