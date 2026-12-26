package library.java.util.concurrent.locks;

import java.util.concurrent.TimeUnit;

/** The one thread always gets the lock; only those who ask see how often it has it. */
public class Lock {
    private int held;

    public void lock() {
        held++;
    }

    public void lockInterruptibly() throws InterruptedException {
        held++;
    }

    public boolean tryLock() {
        held++;
        return true;
    }

    public boolean tryLock(long time, TimeUnit unit) throws InterruptedException {
        held++;
        return true;
    }

    public void unlock() {
        held--;
    }

    public Condition newCondition() {
        return new Condition();
    }

    public boolean isLocked() {
        return held > 0;
    }

    public boolean isHeldByCurrentThread() {
        return held > 0;
    }

    public int getHoldCount() {
        return held;
    }
}
